import Network
import XCTest

@MainActor
extension XCTestCase {
    func shot(_ name: String) {
        let a = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        a.name = name
        a.lifetime = .keepAlways
        add(a)
    }

    /// 动作开始后连续截图，名字里带上过了多少毫秒
    func burst(_ name: String, _ n: Int = 7, every gap: Double = 0) {
        let began = Date()
        var frames: [(Int, XCUIScreenshot)] = []
        for _ in 0..<n {
            let s = XCUIScreen.main.screenshot()
            frames.append((Int(Date().timeIntervalSince(began) * 1000), s))
            if gap > 0 { pause(gap) }
        }
        for (i, f) in frames.enumerated() {
            let a = XCTAttachment(screenshot: f.1)
            a.name = "\(name)-\(i)-\(f.0)ms"
            a.lifetime = .keepAlways
            add(a)
        }
    }

    /// 离开现在这一页：弹出来的就关掉，标签栏上的就回到对话
    func leave(_ app: XCUIApplication) {
        let x = app.buttons["page.close"].firstMatch
        (x.exists ? x : app.buttons["tab.chat"].firstMatch).tap()
        pause(0.6)
    }

    func pause(_ s: Double) { RunLoop.current.run(until: Date().addingTimeInterval(s)) }

    /// 把一段数字记进结果里，方便看位置有没有跳
    func note(_ name: String, _ text: String) {
        let a = XCTAttachment(string: text)
        a.name = name
        a.lifetime = .keepAlways
        add(a)
    }
}

/// 界面测试平时点完一下会等动画停住才往下走，这样截不到中间的样子。
/// Live 让它不等；slow 相当于模拟器菜单里的「慢速动画」，慢 10 倍
enum Live {
    private static var saved: [(Method, IMP)] = []

    static func on(slow: Bool = true) {
        if saved.isEmpty, let c = NSClassFromString("XCUIApplicationProcess") {
            for name in ["waitForQuiescenceIncludingAnimationsIdle:", "waitForQuiescenceIncludingAnimationsIdle:isPreEvent:"] {
                guard let m = class_getInstanceMethod(c, NSSelectorFromString(name)) else { continue }
                let nothing: @convention(block) (AnyObject) -> Void = { _ in }
                saved.append((m, method_setImplementation(m, imp_implementationWithBlock(nothing))))
            }
        }
        setSlow(slow)
    }

    static func off() {
        for (m, i) in saved { method_setImplementation(m, i) }
        saved = []
        setSlow(false)
    }

    private static func setSlow(_ on: Bool) {
        let all = UnsafeMutableRawPointer(bitPattern: -2)
        guard let check = dlsym(all, "notify_register_check"), let set = dlsym(all, "notify_set_state"), let post = dlsym(all, "notify_post") else { return }
        let name = "com.apple.UIKit.SimulatorSlowMotionAnimationState"
        var token: Int32 = 0
        _ = unsafeBitCast(check, to: (@convention(c) (UnsafePointer<CChar>, UnsafeMutablePointer<Int32>) -> UInt32).self)(name, &token)
        _ = unsafeBitCast(set, to: (@convention(c) (Int32, UInt64) -> UInt32).self)(token, on ? 1 : 0)
        _ = unsafeBitCast(post, to: (@convention(c) (UnsafePointer<CChar>) -> UInt32).self)(name)
    }
}

typealias JSON = [String: Any]

/// 界面测试自己带的假服务器：给出任意状态、推送任意事件。只在测试里用，走的是 App 真实的联网代码
final class MockServer: @unchecked Sendable {
    private let queue = DispatchQueue(label: "mock")
    private var listener: NWListener!
    private var streams: [NWConnection] = []
    private var seq = 1
    var state: JSON
    /// 收到 POST/PATCH 等请求时：路径、正文 → 回复。
    /// 回复里可以带 _status（状态码）、_wait（隔几秒再回）、_drop（收到了但不回，直接断开）
    var answer: (String, String, JSON) -> JSON = { _, _, _ in ["ok": true] }
    /// 真服务器（Node）发事件流时是分块传输
    let chunked: Bool
    /// 更早的消息，晚一点才给
    var older: (JSON, Double) = (["items": [], "hasMore": false], 0)
    private(set) var port: UInt16 = 0
    /// 把这台手机的配对取消掉
    private var removed = false

    init(chunked: Bool = true, _ change: (inout JSON) -> Void = { _ in }) throws {
        self.chunked = chunked
        let file = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().appending(path: "Agent/Preview/state.json")
        var s = try JSONSerialization.jsonObject(with: Data(contentsOf: file)) as! JSON
        change(&s)
        state = s
        let tcp = NWProtocolTCP.Options()
        tcp.noDelay = true
        let l = try NWListener(using: NWParameters(tls: nil, tcp: tcp), on: .any)
        listener = l
        let ready = DispatchSemaphore(value: 0)
        l.stateUpdateHandler = { if case .ready = $0 { ready.signal() } }
        l.newConnectionHandler = { [weak self] c in self?.serve(c) }
        l.start(queue: queue)
        ready.wait()
        port = l.port!.rawValue
    }

    /// 关掉服务器，已经连着的也断开
    func stop() {
        listener.cancel()
        queue.sync {
            for c in streams { c.cancel() }
            streams = []
        }
    }

    func remove() {
        queue.sync {
            removed = true
            for c in streams { c.cancel() }
            streams = []
        }
    }

    func push(_ event: JSON) {
        queue.sync {
            seq += 1
            var e = event
            e["seq"] = seq
            let d = Data("data: ".utf8) + (try! JSONSerialization.data(withJSONObject: e)) + Data("\n\n".utf8)
            for c in streams { c.send(content: frame(d), completion: .contentProcessed { _ in }) }
        }
    }

    private func frame(_ d: Data) -> Data {
        chunked ? Data((String(d.count, radix: 16) + "\r\n").utf8) + d + Data("\r\n".utf8) : d
    }

    func item(_ i: JSON) { push(["type": "item", "item": i]) }
    func run(_ state: String, _ label: String? = nil) {
        var r: JSON = ["state": state]
        if let label { r["label"] = label }
        push(["type": "run", "run": r])
    }
    func connector(_ id: String, _ status: String) {
        var c = (state["connectors"] as! [JSON]).first { $0["id"] as? String == id }!
        c["status"] = status
        push(["type": "connector", "connector": c])
    }

    private func serve(_ c: NWConnection) {
        c.start(queue: queue)
        read(c, Data())
    }

    private func read(_ c: NWConnection, _ got: Data) {
        c.receive(minimumIncompleteLength: 1, maximumLength: 1 << 20) { [weak self] d, _, done, error in
            guard let self else { return }
            let all = got + (d ?? Data())
            guard let end = all.range(of: Data("\r\n\r\n".utf8)) else {
                if !done, error == nil { self.read(c, all) }
                return
            }
            let head = String(decoding: all[..<end.lowerBound], as: UTF8.self)
            let length = head.lowercased().components(separatedBy: "\r\n").first { $0.hasPrefix("content-length:") }
                .flatMap { Int($0.dropFirst(15).trimmingCharacters(in: .whitespaces)) } ?? 0
            let body = all[end.upperBound...]
            if body.count < length, !done, error == nil { return self.read(c, all) }
            let words = head.components(separatedBy: " ")
            guard words.count > 1 else { return c.cancel() }
            self.reply(c, words[0], words[1], (try? JSONSerialization.jsonObject(with: Data(body)) as? JSON) ?? [:])
        }
    }

    private func reply(_ c: NWConnection, _ method: String, _ path: String, _ body: JSON) {
        if removed {
            return send(c, ["error": ["code": "auth", "message": "这台设备还没配对，或者已经被取消了。"]], 401, 0)
        }
        if path.hasPrefix("/v1/events") {
            let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\n\(chunked ? "Transfer-Encoding: chunked\r\n" : "")\r\n"
            c.send(content: Data(head.utf8) + frame(Data(": hi\n\n".utf8)), completion: .contentProcessed { _ in })
            streams.append(c)
            return
        }
        var out: JSON = ["ok": true]
        var wait = 0.0
        if method == "GET", path == "/v1/state" {
            out = state
            out["seq"] = seq
        } else if path.hasPrefix("/v1/items?before") {
            (out, wait) = older
        } else if method != "GET" {
            out = answer(method, path, body)
            if out.removeValue(forKey: "_drop") != nil { return c.cancel() }
            wait = out.removeValue(forKey: "_wait") as? Double ?? 0
        }
        let status = out.removeValue(forKey: "_status") as? Int ?? 200
        send(c, out, status, wait)
    }

    private func send(_ c: NWConnection, _ out: JSON, _ status: Int, _ wait: Double) {
        let d = try! JSONSerialization.data(withJSONObject: out)
        queue.asyncAfter(deadline: .now() + wait) {
            c.send(
                content: Data("HTTP/1.1 \(status) \(status == 200 ? "OK" : "No")\r\nContent-Type: application/json\r\nContent-Length: \(d.count)\r\nConnection: close\r\n\r\n".utf8) + d,
                completion: .contentProcessed { _ in c.cancel() })
        }
    }
}
