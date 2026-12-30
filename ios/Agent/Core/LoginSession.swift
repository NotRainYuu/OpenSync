import AuthenticationServices
import Network

/// 打开对方官方的登录页，并接住登录完跳回来的地址。
///
/// Google 这类服务只允许跳回 https 域名或「本机地址」。服务器还没有域名时，由手机自己在
/// 127.0.0.1 上临时接一下，再把结果转交给服务器，所以在家里不用域名也能连。
@MainActor
final class LoginSession: NSObject, ASWebAuthenticationPresentationContextProviding {
    enum Outcome: Equatable {
        /// 手机自己接到了回调，要转交给服务器
        case callback(String)
        /// 服务器那边已经接到了
        case finished
        case cancelled
    }

    private var listener: NWListener?
    private var web: ASWebAuthenticationSession?
    private var query: String?
    private var done: CheckedContinuation<Outcome, Never>?

    /// 开始在本机监听，返回跳转用的地址
    func listen() async throws -> String {
        let p = NWParameters.tcp
        p.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any)
        let l = try NWListener(using: p)
        listener = l
        l.newConnectionHandler = { [weak self] c in Task { @MainActor in self?.serve(c) } }
        let port: UInt16 = try await withCheckedThrowingContinuation { k in
            let once = Once(k)
            l.stateUpdateHandler = { [weak l] s in
                switch s {
                case .ready: once.finish(.success(l?.port?.rawValue ?? 0))
                case let .failed(e): once.finish(.failure(e))
                case .cancelled: once.finish(.failure(CancellationError()))
                default: break
                }
            }
            l.start(queue: .main)
        }
        return "http://127.0.0.1:\(port)"
    }

    /// trusted：登录页就是我们自己的服务器（演示模式），不用再问一次「想使用…登录」
    func open(_ url: URL, trusted: Bool) async -> Outcome {
        let r = await withCheckedContinuation { (k: CheckedContinuation<Outcome, Never>) in
            done = k
            let s = ASWebAuthenticationSession(url: url, callbackURLScheme: "agent") { [weak self] _, error in
                Task { @MainActor in
                    guard let self else { return }
                    if let q = self.query { self.finish(.callback(q)) } else { self.finish(error == nil ? .finished : .cancelled) }
                }
            }
            s.presentationContextProvider = self
            s.prefersEphemeralWebBrowserSession = trusted
            web = s
            if !s.start() { finish(.cancelled) }
        }
        close()
        return r
    }

    func close() {
        listener?.cancel()
        listener = nil
        web = nil
    }

    private func finish(_ o: Outcome) {
        done?.resume(returning: o)
        done = nil
    }

    private func serve(_ c: NWConnection) {
        c.start(queue: .main)
        c.receive(minimumIncompleteLength: 1, maximumLength: 16384) { [weak self] data, _, _, _ in
            let line = data.flatMap { String(data: $0, encoding: .utf8) }?.split(separator: "\r\n").first.map(String.init) ?? ""
            let path = line.split(separator: " ").dropFirst().first.map(String.init) ?? ""
            Task { @MainActor in
                let hit = path.hasPrefix("/oauth/callback?")
                if hit { self?.query = String(path.dropFirst("/oauth/callback?".count)) }
                // 跳到 agent:// 让登录页自己关掉
                let head = hit ? "HTTP/1.1 302 Found\r\nLocation: agent://done\r\n" : "HTTP/1.1 404 Not Found\r\n"
                c.send(
                    content: Data((head + "Content-Length: 0\r\nConnection: close\r\n\r\n").utf8),
                    completion: .contentProcessed { _ in c.cancel() })
            }
        }
    }

    func presentationAnchor(for session: ASWebAuthenticationSession) -> ASPresentationAnchor {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        if let key = scenes.flatMap(\.windows).first(where: \.isKeyWindow) { return key }
        // 点了按钮才会走到这里，所以一定有正在显示的场景
        guard let scene = scenes.first else { preconditionFailure("没有正在显示的窗口") }
        return ASPresentationAnchor(windowScene: scene)
    }
}

/// 监听器会报好几次状态，只把第一次交出去
private final class Once: @unchecked Sendable {
    private let lock = NSLock()
    private var k: CheckedContinuation<UInt16, Error>?
    init(_ k: CheckedContinuation<UInt16, Error>) { self.k = k }

    func finish(_ r: Result<UInt16, Error>) {
        let waiting = lock.withLock {
            defer { k = nil }
            return k
        }
        waiting?.resume(with: r)
    }
}
