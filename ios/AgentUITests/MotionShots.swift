import XCTest

/// 用测试自带的假服务器推事件，看流式、卡片状态变化和滚动位置
@MainActor
final class MotionShots: XCTestCase {
    private var server: MockServer!

    override func setUp() async throws {
        continueAfterFailure = true
        XCUIDevice.shared.appearance = .dark
        XCUIDevice.shared.orientation = .portrait
    }
    override func tearDown() async throws {
        Live.off()
        server?.stop()
    }

    private func launch(_ more: [String] = []) -> XCUIApplication {
        let app = XCUIApplication()
        app.launchArguments = ["-server", "http://127.0.0.1:\(server.port)", "-token", "t"] + more
        app.launch()
        XCTAssertTrue(app.buttons["header.menu"].waitForExistence(timeout: 20))
        pause(1.2)
        return app
    }

    /// 停在最底下：最后一条正好在输入框上面
    private func atBottom(_ app: XCUIApplication, last: String, file: StaticString = #filePath, line: UInt = #line) {
        XCTAssertFalse(app.buttons["chat.toBottom"].exists, "应该停在底部", file: file, line: line)
        let text = app.staticTexts.containing(NSPredicate(format: "label CONTAINS %@", last)).firstMatch.frame
        let field = app.textFields["composer.field"].firstMatch.frame
        note("last-frame", "\(text) composer \(field)")
        XCTAssertLessThan(text.maxY, field.minY, "最后一条藏在输入框后面", file: file, line: line)
        XCTAssertGreaterThan(text.maxY, field.minY - 80, "没有贴着底部", file: file, line: line)
    }

    private static func now() -> Double { (Date().timeIntervalSince1970 * 1000).rounded() }
    private func card(_ id: String, _ c: JSON) -> JSON { ["id": id, "at": Self.now(), "kind": "card", "card": c] }

    func testStreaming() throws {
        server = try MockServer { s in s["demo"] = false; s["ai"] = Self.configured(s) }
        let app = launch()
        server.item(["id": "q1", "at": Self.now(), "kind": "user", "text": "帮我看看这周末去哪玩"])
        server.run("thinking")
        burst("dots", 4)
        pause(0.5)
        server.run("tool", "正在看周末的天气")
        server.item(card("p1", ["type": "progress", "done": false, "steps": [
            ["id": "s1", "label": "看周末的天气", "state": "done"], ["id": "s2", "label": "找两小时内能到的地方", "state": "doing", "connectorId": "googlemaps"],
        ]]))
        burst("tool", 4)
        pause(0.6)
        shot("tool-end")
        server.item(card("p1", ["type": "progress", "done": true, "steps": [
            ["id": "s1", "label": "看周末的天气", "state": "done"], ["id": "s2", "label": "找两小时内能到的地方", "state": "done", "connectorId": "googlemaps"],
        ]]))
        server.run("thinking")
        pause(0.7)
        shot("dots-after-tool")
        let full = "周六晴，**28 度**，适合出门。两小时内能到的有三个：\n\n1. **考艾**：开车 2 小时，山里凉快\n2. **安帕瓦**：开车 1.5 小时，傍晚有水上市场\n3. **芭提雅**：开车 2 小时，能下水\n\n想安静就去考艾，我可以顺便看看住的地方，也能看[官网](https://example.com/)。要我把 `周六` 空出来吗？"
        server.item(["id": "a1", "at": Self.now(), "kind": "agent", "text": "", "streaming": true])
        server.run("writing")
        let cs = Array(full)
        var i = 0
        while i < cs.count {
            let n = min(4, cs.count - i)
            server.push(["type": "delta", "id": "a1", "text": String(cs[i..<(i + n)])])
            i += n
            if i == 4 { burst("grow", 5) } else if i % 40 == 0 { shot("stream-\(i)") } else { pause(0.03) }
        }
        server.item(["id": "a1", "at": Self.now(), "kind": "agent", "text": full, "replies": ["看看考艾住哪", "周六空出来", "换个近一点的"]])
        server.run("idle")
        burst("stream-done", 5)
        pause(0.8)
        shot("stream-end")
        XCTAssertLessThan(app.buttons["reply.2"].frame.maxY, app.textFields["composer.field"].firstMatch.frame.minY - 8, "建议回答没有全部露出来")

        // 往上翻以后再写字，看着的内容不能动
        app.swipeDown(velocity: .slow)
        pause(1)
        server.item(["id": "a2", "at": Self.now(), "kind": "agent", "text": "还有一件事。", "streaming": true])
        pause(0.4)
        let probe = app.staticTexts.containing(NSPredicate(format: "label CONTAINS '帮我看看这周末'")).firstMatch
        let before = probe.frame
        for _ in 0..<20 {
            server.push(["type": "delta", "id": "a2", "text": "这是后面继续写出来的一大段文字，"])
            pause(0.03)
        }
        pause(0.5)
        note("scrolled-up-frames", "before \(before)\nafter \(probe.frame)")
        XCTAssertEqual(before.minY, probe.frame.minY, accuracy: 1, "往上翻时内容跳了")
        shot("scrolled-up")
        app.buttons["chat.toBottom"].tap()
        pause(0.8)
        shot("scrolled-back")
    }

    nonisolated private static func configured(_ s: JSON) -> JSON {
        var ai = s["ai"] as! JSON
        ai["configured"] = true
        ai["preset"] = "deepseek"
        ai["name"] = "DeepSeek"
        ai["model"] = "deepseek-flash"
        ai["keyHint"] = "1a2b"
        return ai
    }

    func testMarkdown() throws {
        let text = """
        ## 周末去考艾
        先看[官网](https://example.com/)，再定 *哪天* 去。**周六** 最好，用 `09:00` 出发。

        - 开车 2 小时
        - 路上可以停
          - 水果摊
          - 咖啡店
        1. 先订房
        2. 再加油

        > 山里晚上只有 **18 度**，带件外套。

        ```swift
        let trip = Trip(from: "厦门", to: "考艾", at: .saturday)
        print(trip)
        ```

        | 住处 | 每晚 |
        | --- | --- |
        | 山景小屋 | ¥2,400 |
        | 湖边营地 | ¥900 |
        """
        server = try MockServer { s in
            s["demo"] = false
            s["ai"] = Self.configured(s)
            s["items"] = [["id": "u", "at": Self.at(0), "kind": "user", "text": "周末去哪"], ["id": "m", "at": Self.at(1), "kind": "agent", "text": text]]
        }
        let app = launch()
        shot("markdown-end")
        app.swipeDown(velocity: .slow)
        pause(0.8)
        shot("markdown-top")
        let link = app.links["官网"].firstMatch
        XCTAssertTrue(link.exists, "找不到链接")
        if link.exists { link.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5)).tap() }
        pause(2.5)
        shot("link-open")
    }

    func testLoadOlder() throws {
        server = try MockServer { s in
            s["items"] = (1...30).map { n -> JSON in
                ["id": "m\(n)", "at": 1_798_000_000_000.0 + Double(n) * 1000, "kind": n % 3 == 0 ? "user" : "agent", "text": "第 \(n) 条消息\n这是第二行"]
            }
            s["hasMore"] = true
        }
        server.older = (["items": (1...25).map { n -> JSON in
            ["id": "o\(n)", "at": 1_797_990_000_000.0 + Double(n) * 1000, "kind": n % 3 == 0 ? "user" : "agent", "text": "更早的第 \(n) 条\n这是第二行"]
        }, "hasMore": false], 9)
        let app = launch()
        for _ in 0..<5 { app.swipeDown(velocity: .fast) }
        pause(0.7)
        XCTAssertFalse(app.staticTexts.containing(NSPredicate(format: "label CONTAINS '更早的'")).firstMatch.exists)
        let probe = app.staticTexts.containing(NSPredicate(format: "label CONTAINS '第 4 条消息'")).firstMatch
        let before = probe.frame
        shot("older-before")
        _ = app.staticTexts.containing(NSPredicate(format: "label CONTAINS '更早的'")).firstMatch.waitForExistence(timeout: 12)
        pause(0.8)
        let after = probe.frame
        shot("older-after")
        note("older-frames", "before \(before)\nafter \(after)")
        XCTAssertEqual(before.minY, after.minY, accuracy: 2, "加载更早的消息时位置跳了")

        // 翻到更早的地方，去别的 App 转一圈再回来，还停在那里
        for _ in 0..<2 { app.swipeDown(velocity: .slow) }
        pause(0.8)
        let old = app.staticTexts.containing(NSPredicate(format: "label CONTAINS '更早的'")).allElementsBoundByIndex.first { $0.isHittable && $0.frame.minY > 200 }
        let mark = old?.label ?? ""
        let place = old?.frame.minY ?? 0
        XCUIDevice.shared.press(.home)
        pause(2)
        app.activate()
        pause(2)
        shot("older-back")
        XCTAssertEqual(app.staticTexts[mark].firstMatch.frame.minY, place, accuracy: 3, "回来以后，正在看的旧消息没了")
        // 确实又接上了：新来的一条要能收到
        server.item(["id": "new", "at": Self.now(), "kind": "agent", "text": "回来以后的新消息"])
        XCTAssertTrue(app.staticTexts["回来以后的新消息"].waitForExistence(timeout: 5), "回到前台以后没有重新接上")
    }

    /// 没发出去的消息：App 被关掉再打开还在，能重发，也能删掉
    func testUnsentIsKept() throws {
        server = try MockServer { s in s["demo"] = false; s["ai"] = Self.configured(s) }
        server.answer = { _, path, _ in path == "/v1/messages" ? ["_drop": true] : ["ok": true] }
        var app = launch()
        func say(_ t: String) {
            app.textFields["composer.field"].firstMatch.tap()
            app.typeText(t)
            app.buttons["composer.send"].tap()
        }
        say("第一句，没有网")
        XCTAssertTrue(app.buttons["unsent.resend"].waitForExistence(timeout: 10))
        say("第二句")
        pause(1)
        shot("unsent")
        XCTAssertEqual(app.buttons.matching(identifier: "unsent.resend").count, 2)
        app.terminate()

        app = launch(["-keep", "YES"])
        shot("unsent-kept")
        XCTAssertEqual(app.buttons.matching(identifier: "unsent.resend").count, 2, "App 关掉以后，没发出去的消息丢了")
        app.buttons.matching(identifier: "unsent.discard").element(boundBy: 1).tap()
        pause(0.8)
        XCTAssertFalse(app.staticTexts["你说：第二句"].exists, "删掉以后还在")
        server.answer = { [server] _, path, body in
            guard path == "/v1/messages" else { return ["ok": true] }
            DispatchQueue.global().async { server!.item(["id": body["id"]!, "at": 1_798_300_000_000.0, "kind": "user", "text": body["text"]!]) }
            return ["ok": true]
        }
        app.buttons["unsent.resend"].firstMatch.tap()
        pause(1.5)
        shot("unsent-resent")
        XCTAssertFalse(app.buttons["unsent.resend"].exists, "重发成功以后还标着没发出去")
        app.terminate()
        app = launch(["-keep", "YES"])
        XCTAssertFalse(app.buttons["unsent.resend"].exists, "已经送到的又冒出来了")
    }

    /// 服务器不收的，放回输入框，不留一个永远发不出去的气泡
    func testRefused() throws {
        server = try MockServer { s in s["demo"] = false; s["ai"] = Self.configured(s) }
        server.answer = { _, path, _ in
            path == "/v1/messages" ? ["_status": 400, "error": ["code": "too_many", "message": "一次最多发 10 个附件，分两次发。"]] : ["ok": true]
        }
        let app = launch()
        app.textFields["composer.field"].firstMatch.tap()
        app.typeText("把这些都看一遍")
        app.buttons["composer.send"].tap()
        XCTAssertTrue(app.buttons["toast"].waitForExistence(timeout: 8))
        pause(0.5)
        shot("refused")
        XCTAssertEqual(app.textFields["composer.field"].firstMatch.value as? String, "把这些都看一遍", "没有放回输入框")
        XCTAssertFalse(app.staticTexts["你说：把这些都看一遍"].exists)
        XCTAssertFalse(app.buttons["unsent.resend"].exists)
    }

    nonisolated private static func basket(_ n: Int) -> JSON {
        ["type": "basket", "title": "海边便利店", "currency": "¥", "fee": 20, "confirm": "下单", "status": "editing",
         "items": [["id": "a", "name": "冰美式", "price": 55, "qty": n], ["id": "b", "name": "饭团", "price": 35, "qty": 1]]]
    }

    /// 网慢的时候连着点「多一件」，一件都不能少
    func testBasketTaps() throws {
        server = try MockServer { s in
            s["demo"] = false
            s["ai"] = Self.configured(s)
            s["items"] = [["id": "u", "at": Self.at(0), "kind": "user", "text": "买点喝的"], ["id": "b", "at": Self.at(1), "kind": "card", "card": Self.basket(1)]]
        }
        var last = 1
        server.answer = { [server] _, path, body in
            guard path.hasSuffix("/action"), let n = body["qty"] as? Int else { return ["ok": true] }
            last = n
            DispatchQueue.global().asyncAfter(deadline: .now() + 0.25) { server!.item(["id": "b", "at": Self.at(1), "kind": "card", "card": Self.basket(n)]) }
            return ["ok": true, "_wait": 0.3]
        }
        let app = launch()
        let plus = app.buttons["card.basket.plus.a"].firstMatch
        plus.tap(withNumberOfTaps: 4, numberOfTouches: 1)
        plus.tap(withNumberOfTaps: 3, numberOfTouches: 1)
        pause(2.5)
        shot("basket-taps")
        XCTAssertEqual(last, 8, "服务器收到的数量不对")
        XCTAssertTrue(app.staticTexts["8 件"].exists, "显示的数量不对")
    }

    /// 在设置里的时候：它有话说会弹出来，点了回到那一条；配对被取消了要说清楚
    func testNoticeAndRemoved() throws {
        server = try MockServer { s in s["demo"] = false; s["ai"] = Self.configured(s) }
        let app = launch()
        func settings() {
            app.buttons["header.menu"].tap()
            pause(0.6)
            app.buttons["menu.settings"].tap()
            pause(1)
        }
        settings()
        server.item(["id": "say", "at": Self.now(), "kind": "agent", "text": "房东回信了，说周四上午可以。"])
        server.push(["type": "notify", "title": "Agent", "body": "房东回信了，说周四上午可以。", "itemId": "say"])
        XCTAssertTrue(app.buttons["toast"].firstMatch.waitForExistence(timeout: 5), "在别的页面时没有弹出来")
        pause(0.5)
        shot("notice")
        // 底下的对话里也有一个，点上面这个
        app.buttons.matching(identifier: "toast").allElementsBoundByIndex.last { $0.isHittable }!.tap()
        pause(1.5)
        shot("notice-jumped")
        XCTAssertFalse(app.buttons["page.close"].exists, "点了以后设置还开着")
        XCTAssertTrue(app.staticTexts["房东回信了，说周四上午可以。"].firstMatch.isHittable)
        // 正看着最新的一条，就不用再弹一遍
        server.push(["type": "notify", "title": "Agent", "body": "就在眼前的一句", "itemId": "say"])
        pause(1)
        XCTAssertFalse(app.buttons["toast"].exists, "已经在眼前了还弹")

        settings()
        server.remove()
        XCTAssertTrue(app.descendants(matching: .any)["pair.removed"].firstMatch.waitForExistence(timeout: 10), "没有说为什么回到了配对页")
        pause(0.8)
        shot("removed")
        XCTAssertFalse(app.buttons["page.close"].exists, "设置还盖在上面")
    }

    func testCards() throws {
        server = try MockServer { s in
            s["demo"] = false
            s["ai"] = Self.configured(s)
            s["items"] = [
                ["id": "u", "at": Self.at(0), "kind": "user", "text": "帮我连上 Notion，再给房东回信"],
                ["id": "c1", "at": Self.at(1), "kind": "card", "card": ["type": "connect", "connectorId": "notion", "status": "idle", "then": "记清单", "alternatives": ["todoist"]]],
                ["id": "c2", "at": Self.at(2), "kind": "card", "card": Self.approval],
            ]
        }
        let app = launch()
        shot("cards-0")
        // 「改用」和「先不连」各占各的地方，不能点一个成了另一个
        let other = app.buttons["card.connect.other.todoist"].firstMatch.frame, skip = app.buttons["card.connect.skip"].firstMatch.frame
        note("choices", "\(other) \(skip)")
        XCTAssertLessThanOrEqual(other.maxY, skip.minY + 0.5)
        XCTAssertGreaterThanOrEqual(other.height, 43.5)
        app.buttons["card.connect.button"].firstMatch.tap()
        pause(1)
        shot("auth-0")
        server.answer = { [server] _, path, _ in
            if path.hasSuffix("/connect") {
                DispatchQueue.global().asyncAfter(deadline: .now() + 0.1) { server!.connector("notion", "connecting") }
                return ["ok": true, "status": "connecting"]
            }
            return ["ok": true]
        }
        app.buttons["auth.connect"].tap()
        burst("connecting", 4)
        pause(0.8)
        shot("connecting-end")
        var c: JSON = ["type": "connect", "connectorId": "notion", "status": "on", "then": "记清单"]
        server.connector("notion", "on")
        server.item(["id": "c1", "at": Self.at(1), "kind": "card", "card": c])
        burst("connected", 6)
        pause(0.5)

        app.buttons["card.approval.always"].tap()
        app.buttons["card.approval.confirm"].tap()
        var a = Self.approval
        a["status"] = "sending"
        a["undoUntil"] = Self.now() + 5000
        server.item(["id": "c2", "at": Self.at(2), "kind": "card", "card": a])
        pause(1)
        shot("approval-undo")
        a["status"] = "done"
        a["auto"] = true
        server.item(["id": "c2", "at": Self.at(2), "kind": "card", "card": a])
        burst("approval-done", 5)
        pause(0.5)

        server.connector("notion", "off")
        c["status"] = "failed"
        c["error"] = "Notion 那边没有回应，等一下再试。"
        server.item(card("c3", c))
        c["status"] = "expired"
        c["error"] = nil
        server.item(card("c4", c))
        a["auto"] = nil
        a["status"] = "failed"
        a["error"] = "连不上 Gmail，过一会儿再试。"
        a["retry"] = true
        a["body"] = nil
        a["danger"] = true
        server.item(card("c5", a))
        // 不能照原样再做的，只留原因
        a["retry"] = nil
        a["error"] = "Gmail 说这个地址不存在。"
        server.item(card("c5b", a))
        a["error"] = nil
        a["status"] = "denied"
        server.item(card("c6", a))
        pause(1)
        shot("cards-failed")
        atBottom(app, last: "没有执行")
        app.swipeDown(velocity: .slow)
        pause(0.6)
        shot("cards-failed-2")
        app.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: 30, dy: 20)).tap()
        pause(1)
        shot("cards-top")
    }

    /// 一口气来好几条事件，最后一条也要马上显示
    /// 填错的那一格标出来，改了就不再标
    func testWrongField() throws {
        server = try MockServer { s in
            s["connectors"] = (s["connectors"] as! [JSON]).map { c in
                var c = c
                if c["id"] as? String == "github" { c["status"] = "off" }
                return c
            }
        }
        server.answer = { _, path, _ in path.hasSuffix("/connect") ? ["ok": false, "error": "GitHub 不认这个令牌，重新复制一次。", "field": "token"] : ["ok": true] }
        let app = launch()
        app.buttons["header.connect"].tap()
        pause(0.8)
        let github = app.buttons["connector.github"].firstMatch
        for _ in 0..<4 where !github.isHittable {
            app.swipeUp()
            pause(0.4)
        }
        github.tap()
        pause(0.8)
        app.buttons["connector.connect"].firstMatch.tap()
        pause(1)
        let field = app.descendants(matching: .any)["auth.field.token"].firstMatch
        field.tap()
        field.typeText("abc")
        app.buttons["auth.connect"].tap()
        let why = app.staticTexts.matching(NSPredicate(format: "label CONTAINS '不认这个令牌'")).firstMatch
        XCTAssertTrue(why.waitForExistence(timeout: 5))
        pause(0.6)
        shot("wrong-field")
        XCTAssertGreaterThan(why.frame.minY, field.frame.minY, "原因应该写在那一格下面")
        XCTAssertLessThanOrEqual(why.frame.maxY, app.buttons["auth.connect"].frame.minY, "原因被底下的按钮盖住了")
        field.typeText("d")
        pause(0.6)
        XCTAssertFalse(why.exists, "改了以后就不该再标")
    }

    func testBurst() throws {
        server = try MockServer { s in s["demo"] = false; s["ai"] = Self.configured(s) }
        let app = launch()
        for i in 1...16 {
            server.connector("notion", i % 2 == 0 ? "on" : "off")
            for k in 1...(i % 4 + 1) { server.item(["id": "b\(i)-\(k)", "at": Self.now(), "kind": "agent", "text": "第 \(i) 轮，第 \(k) 条"]) }
            pause(0.5)
            shot(String(format: "burst-%02d-of-%d", i, i % 4 + 1))
        }
        XCTAssertTrue(app.staticTexts["第 16 轮，第 1 条"].exists)
    }

    func testCall() throws {
        server = try MockServer { s in
            s["demo"] = false
            s["ai"] = Self.configured(s)
            s["items"] = [["id": "u", "at": Self.at(0), "kind": "user", "text": "帮我打给牙医改时间"], ["id": "k", "at": Self.at(1), "kind": "card", "card": Self.call]]
        }
        let app = launch()
        shot("call-0-waiting")
        app.buttons["card.call.dial"].tap()
        var c = Self.call
        func put() { server.item(["id": "k", "at": Self.at(1), "kind": "card", "card": c]) }
        c["status"] = "dialing"
        put()
        pause(0.9)
        shot("call-1-dialing")
        shot("call-1-dialing-b")
        c["status"] = "live"
        c["startedAt"] = Self.now()
        put()
        var lines: [JSON] = []
        for (who, text) in [("them", "你好，微笑牙科。"), ("ai", "你好，我是 AI 助理，代客人打来，通话会转成文字。想把明天 11 点的预约改到下午 3 点半。"), ("them", "稍等，我看一下……3 点半可以。"), ("ai", "太好了，那就 3 点半，谢谢。")] {
            lines.append(["who": who, "text": text])
            c["lines"] = lines
            put()
            if lines.count == 3 { burst("call-line", 5) }
            pause(0.7)
        }
        shot("call-2-live")
        c["status"] = "ended"
        c["endedAt"] = Self.now()
        c["result"] = "改好了，明天 15:30"
        put()
        pause(0.8)
        shot("call-3-ended")
    }

    func testOffline() throws {
        server = try MockServer { s in s["demo"] = false }
        let app = launch()
        shot("setup-ai")
        app.textFields["composer.field"].firstMatch.tap()
        app.typeText("在吗")
        app.buttons["composer.send"].tap()
        burst("send", 6)
        pause(0.5)
        shot("send-end")
        app.buttons["接上 AI"].tap()
        pause(1)
        shot("setup-ai-page")
        app.buttons["page.close"].firstMatch.tap()
        pause(0.6)
        server.stop()
        pause(2)
        shot("offline")
        app.buttons["先看演示"].tap()
        burst("toast", 4, every: 0.1)
        pause(0.8)
        shot("toast-end")
    }

    /// 什么都还没有的时候，每一页怎么说
    func testEmpty() throws {
        server = try MockServer { s in
            s["demo"] = false
            s["ai"] = Self.configured(s)
            for k in ["items", "reminders", "activities", "memories", "grants"] { s[k] = [JSON]() }
            s["hasMore"] = false
        }
        let app = launch()
        shot("empty-chat")
        for p in ["upcoming", "activity", "memory"] {
            app.buttons["header.menu"].tap()
            pause(0.6)
            app.buttons["menu.\(p)"].tap()
            pause(1)
            shot("empty-\(p)")
            if p == "upcoming" {
                app.buttons["新建一条"].tap()
                pause(0.8)
                shot("reminder-new")
                app.buttons["关闭"].firstMatch.tap()
                pause(0.6)
            }
            if p == "memory" {
                app.buttons["先告诉它一件事"].tap()
                pause(0.8)
                shot("memory-new")
                app.buttons["关闭"].firstMatch.tap()
                pause(0.6)
            }
            leave(app)
        }
    }

    /// 填密钥、测试、出错和成功的样子。密钥是假的，只发给测试自带的假服务器
    func testAISetup() throws {
        server = try MockServer { s in s["demo"] = false }
        var good = false
        server.answer = { _, path, _ in
            guard path.contains("/ai/test") else { return ["ok": true] }
            return good
                ? ["ok": true, "message": "可以用。", "ms": 820, "checks": [["label": "能连上", "ok": true], ["label": "密钥对", "ok": true], ["label": "会用工具", "ok": true, "detail": "能自己查日程和天气"]]]
                : ["ok": false, "message": "密钥不对。回 DeepSeek 重新复制一次。", "checks": [["label": "能连上", "ok": true], ["label": "密钥对", "ok": false, "detail": "对方说这个密钥没有用"]]]
        }
        let app = launch()
        app.buttons["接上 AI"].tap()
        pause(0.8)
        app.secureTextFields["ai.key"].firstMatch.tap()
        app.typeText("not-a-real-key")
        app.swipeUp()
        pause(0.5)
        app.buttons["ai.test"].tap()
        pause(1)
        app.swipeUp()
        pause(0.5)
        shot("ai-test-bad")
        good = true
        app.buttons["ai.test"].tap()
        pause(1)
        shot("ai-test-good")
    }

    nonisolated private static func at(_ n: Int) -> Double { 1_798_250_000_000.0 + Double(n) * 40_000 }

    nonisolated private static let approval: JSON = [
        "type": "approval", "connectorId": "gmail", "title": "发送邮件",
        "rows": [["label": "发给", "value": "房东"], ["label": "时间", "value": "明天 15:30", "was": "11:00"]],
        "body": "你好，周四上午我在家。\n谢谢", "editable": true, "confirm": "发送", "deny": "不发", "done": "已发送", "always": "以后给房东的回信直接发",
        "status": "waiting",
    ]
    nonisolated private static let call: JSON = [
        "type": "call", "name": "微笑牙科", "number": "202 555 0118", "purpose": "把明天 11:00 的预约改到 15:30",
        "shares": [["id": "h1", "label": "称呼", "value": "你在诊所登记的名字", "on": true], ["id": "h2", "label": "你的电话", "value": "尾号 88，用于核对", "on": false]],
        "status": "waiting", "lines": [], "simulated": true,
    ]
}
