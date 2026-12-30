import Foundation

/// 服务器地址和访问令牌。令牌放在钥匙串里
struct Server: Equatable {
    var url: URL
    var token: String
}

struct APIError: LocalizedError, Equatable {
    var code: String
    var message: String
    /// 服务器回的状态码。没连上就是 0
    var status = 0
    var errorDescription: String? { message }
    /// 服务器看过了，不肯收。原样再来一次也一样
    var isRefusal: Bool { (400..<500).contains(status) && ![401, 408, 429].contains(status) }

    static let offline = APIError(code: "offline", message: "连不上服务器。看看它开着没有，和手机在不在同一个网络。")
    /// 手机自己没有网。第一次连家里的服务器时，系统还在问「允许访问本地网络吗」，也是这样
    static let noNetwork = APIError(code: "offline", message: "手机没有网络，或者没允许用「本地网络」。去系统设置的「隐私与安全性」里看看。")
    static let slow = APIError(code: "timeout", message: "等了太久没有回应，再试一次。")
}

struct API {
    var server: Server
    /// 给很慢的请求用，例如检查 AI：服务器要真的问它两次
    static let patience: TimeInterval = 200
    private static let session: URLSession = {
        let c = URLSessionConfiguration.default
        // 每个请求自己定要等多久，这里只是上限
        c.timeoutIntervalForRequest = Self.patience
        c.waitsForConnectivity = false
        c.requestCachePolicy = .reloadIgnoringLocalCacheData
        return URLSession(configuration: c)
    }()

    /// 相对地址变成完整地址，例如头像和附件
    func absolute(_ path: String) -> URL? { URL(string: path, relativeTo: server.url)?.absoluteURL }

    func request(_ method: String, _ path: String, body: Data? = nil, type: String = "application/json") -> URLRequest {
        var r = URLRequest(url: absolute(path) ?? server.url)
        r.httpMethod = method
        r.timeoutInterval = 30
        r.setValue("Bearer \(server.token)", forHTTPHeaderField: "Authorization")
        if let body {
            r.httpBody = body
            r.setValue(type, forHTTPHeaderField: "Content-Type")
        }
        return r
    }

    @discardableResult
    func call(_ method: String, _ path: String, _ json: [String: Any]? = nil, wait: TimeInterval = 30) async throws -> Data {
        var r = request(method, path, body: try json.map { try JSONSerialization.data(withJSONObject: $0) })
        r.timeoutInterval = wait
        return try await Self.data(for: r)
    }

    func get<T: Decodable>(_ type: T.Type, _ path: String, wait: TimeInterval = 30) async throws -> T {
        try Self.decode(type, from: await call("GET", path, wait: wait))
    }

    func send<T: Decodable>(_ type: T.Type, _ method: String, _ path: String, _ json: [String: Any]? = nil, wait: TimeInterval = 30) async throws -> T {
        try Self.decode(type, from: await call(method, path, json, wait: wait))
    }

    func upload(_ data: Data, name: String, mime: String, to path: String) async throws -> Data {
        try await Self.data(for: request("POST", path, body: data, type: mime))
    }

    /// 事件流。先给一个 nil，表示接通了；断开时抛错或正常结束，由调用方重连
    func events(since seq: Int) -> AsyncThrowingStream<ServerEvent?, Error> {
        var r = request("GET", "/v1/events?since=\(seq)")
        r.setValue("text/event-stream", forHTTPHeaderField: "Accept")
        r.timeoutInterval = 45
        let req = r
        return AsyncThrowingStream { continuation in
            let task = Task {
                do {
                    let (bytes, response) = try await Self.session.bytes(for: req)
                    let status = (response as? HTTPURLResponse)?.statusCode ?? 0
                    guard status == 200 else {
                        var d = Data()
                        for try await b in bytes { d.append(b) }
                        throw Self.refusal(d, status)
                    }
                    continuation.yield(nil)
                    for try await line in bytes.lines where line.hasPrefix("data:") {
                        let json = Data(line.dropFirst(5).utf8)
                        if let e = try? JSONDecoder().decode(ServerEvent.self, from: json) { continuation.yield(e) }
                    }
                    continuation.finish()
                } catch {
                    continuation.finish(throwing: error)
                }
            }
            continuation.onTermination = { _ in task.cancel() }
        }
    }

    // MARK: 配对

    /// 配对二维码或链接：agent://pair?url=http://192.168.1.5:8787&code=123456
    static func parsePairLink(_ text: String) -> (url: String, code: String)? {
        guard let c = URLComponents(string: text), c.scheme == "agent", c.host == "pair",
            let url = c.queryItems?.first(where: { $0.name == "url" })?.value,
            let code = c.queryItems?.first(where: { $0.name == "code" })?.value
        else { return nil }
        return (url, code)
    }

    /// 你随手填的地址补全成 URL。公网地址必须用 https，密钥和对话不能明文过公网
    static func normalize(_ text: String) throws -> URL {
        var s = text.trimmingCharacters(in: .whitespacesAndNewlines)
        while s.hasSuffix("/") { s.removeLast() }
        if !s.contains("://") { s = (isPrivate(host: s.split(separator: ":").first.map(String.init) ?? s) ? "http://" : "https://") + s }
        guard let url = URL(string: s), let host = url.host(), !host.isEmpty else {
            throw APIError(code: "url", message: "地址不对，应该像 192.168.1.5:8787 或 https://agent.example.com。")
        }
        if url.scheme == "http", !isPrivate(host: host) {
            throw APIError(code: "insecure", message: "公网地址要用 https 开头，不然别人能看到对话。")
        }
        return url
    }

    static func isPrivate(host: String) -> Bool {
        if host == "localhost" || host.hasSuffix(".local") || host == "::1" || host == "[::1]" { return true }
        let parts = host.split(separator: ".", omittingEmptySubsequences: false)
        let p = parts.compactMap { UInt8($0) }
        guard parts.count == 4, p.count == 4 else { return false }
        // 100.64–127 是 Tailscale 用的地址段，本身已加密
        return p[0] == 10 || p[0] == 127 || (p[0] == 192 && p[1] == 168) || (p[0] == 172 && (16...31).contains(p[1]))
            || (p[0] == 169 && p[1] == 254) || (p[0] == 100 && (64...127).contains(p[1]))
    }

    static func pair(address: String, code: String, device: String) async throws -> Server {
        struct Reply: Decodable { var token: String }
        let url = try normalize(address)
        var r = URLRequest(url: url.appending(path: "v1/pair"))
        r.httpMethod = "POST"
        r.timeoutInterval = 12
        r.setValue("application/json", forHTTPHeaderField: "Content-Type")
        r.httpBody = try JSONSerialization.data(withJSONObject: ["code": code, "device": device])
        let end = Date.now + 25
        while true {
            do {
                let reply = try decode(Reply.self, from: await data(for: r))
                return Server(url: url, token: reply.token)
            } catch let e as APIError where e == .noNetwork && isPrivate(host: url.host() ?? "") && Date.now < end {
                // 等你在系统的提问上点「允许」，点完接着连，不用再按一次
                try await Task.sleep(for: .seconds(0.7))
            }
        }
    }

    // MARK: 内部

    private static func data(for request: URLRequest) async throws -> Data {
        let data: Data
        let response: URLResponse
        do {
            (data, response) = try await session.data(for: request)
        } catch is CancellationError {
            throw CancellationError()
        } catch {
            let code = (error as? URLError)?.code
            if code == .cancelled { throw CancellationError() }
            if code == .notConnectedToInternet { throw APIError.noNetwork }
            throw code == .timedOut && request.timeoutInterval > 60 ? APIError.slow : APIError.offline
        }
        let status = (response as? HTTPURLResponse)?.statusCode ?? 0
        if (200..<300).contains(status) { return data }
        throw refusal(data, status)
    }

    /// 服务器说的原因
    static func refusal(_ data: Data, _ status: Int) -> APIError {
        struct Reply: Decodable { var error: Inner; struct Inner: Decodable { var code: String; var message: String } }
        if let e = try? JSONDecoder().decode(Reply.self, from: data).error { return APIError(code: e.code, message: e.message, status: status) }
        return APIError(code: "http\(status)", message: "服务器出错了（\(status)）。", status: status)
    }

    private static func decode<T: Decodable>(_ type: T.Type, from data: Data) throws -> T {
        do { return try JSONDecoder().decode(type, from: data) } catch {
            throw APIError(code: "decode", message: "服务器的回复读不懂，可能版本不一样。")
        }
    }
}

/// 钥匙串里存服务器地址和令牌
enum Keychain {
    private static let base: [String: Any] = [
        kSecClass as String: kSecClassGenericPassword,
        kSecAttrService as String: "agent.server",
        kSecAttrAccount as String: "main",
    ]

    static func load() -> Server? {
        var q = base
        q[kSecReturnData as String] = true
        var out: CFTypeRef?
        guard SecItemCopyMatching(q as CFDictionary, &out) == errSecSuccess, let d = out as? Data,
            let o = try? JSONSerialization.jsonObject(with: d) as? [String: String],
            let url = o["url"].flatMap(URL.init(string:)), let token = o["token"]
        else { return nil }
        return Server(url: url, token: token)
    }

    static func save(_ s: Server?) {
        SecItemDelete(base as CFDictionary)
        guard let s, let d = try? JSONSerialization.data(withJSONObject: ["url": s.url.absoluteString, "token": s.token]) else { return }
        var q = base
        q[kSecValueData as String] = d
        q[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        SecItemAdd(q as CFDictionary, nil)
    }
}
