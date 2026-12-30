import XCTest

/// 连真的服务器（演示模式）从头走一遍：对话 → 连接 → 确认 → 打电话 → 点外卖。
/// 服务器由 CI 先启动：AGENT_DEMO=1 AGENT_TOKEN=uitest
@MainActor
final class WalkTests: XCTestCase {
    private var app: XCUIApplication!

    override func setUp() async throws {
        continueAfterFailure = false
        XCUIDevice.shared.appearance = .dark
        XCUIDevice.shared.orientation = .portrait
        try await reset()
        app = XCUIApplication()
        app.launchArguments = ["-server", "http://127.0.0.1:8787", "-token", "uitest"]
        app.launch()
        XCTAssertTrue(app.buttons["header.menu"].waitForExistence(timeout: 20))
    }
    /// 没走通时，留一张停在哪里的截图
    override func record(_ issue: XCTIssue) {
        shot("walk-stuck")
        super.record(issue)
    }

    @discardableResult
    private func call(_ method: String, _ path: String, _ body: JSON = [:], raw: Data? = nil) async throws -> JSON {
        var r = URLRequest(url: URL(string: "http://127.0.0.1:8787\(path)")!)
        r.httpMethod = method
        r.setValue("Bearer uitest", forHTTPHeaderField: "Authorization")
        if method != "GET" { r.httpBody = try raw ?? JSONSerialization.data(withJSONObject: body) }
        let (d, _) = try await URLSession.shared.data(for: r)
        return (try? JSONSerialization.jsonObject(with: d) as? JSON) ?? [:]
    }
    private func reset() async throws {
        try await call("POST", "/v1/reset")
        for id in ["googlecalendar", "gmail", "phone"] { try await call("POST", "/v1/connectors/\(id)/disconnect") }
        let s = try await call("GET", "/v1/state")
        for r in s["reminders"] as? [JSON] ?? [] { try await call("DELETE", "/v1/reminders/\(r["id"]!)") }
    }

    private func send(_ text: String) {
        let f = app.descendants(matching: .any)["composer.field"].firstMatch
        XCTAssertTrue(f.waitForExistence(timeout: 5))
        f.tap()
        f.typeText(text)
        app.buttons["composer.send"].tap()
    }
    /// 等到出现一个能点的，点最新的那个：前面已经处理过的卡片还在
    private func tap(_ id: String, _ timeout: Double = 15) {
        let end = Date().addingTimeInterval(timeout)
        while Date() < end {
            if let b = app.buttons.matching(identifier: id).allElementsBoundByIndex.last(where: { $0.exists && $0.isEnabled && $0.isHittable }) {
                pause(0.4)
                return b.tap()
            }
            pause(0.15)
        }
        // 没点成：留下整棵元素树，看是被什么挡住的
        let tree = XCTAttachment(string: app.debugDescription)
        tree.name = "walk-stuck-tree"
        tree.lifetime = .keepAlways
        add(tree)
        XCTFail("没有出现能点的 \(id)")
    }
    private func see(_ text: String, _ timeout: Double = 20) {
        let e = app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS %@", text)).firstMatch
        XCTAssertTrue(e.waitForExistence(timeout: timeout), "没有看到「\(text)」")
    }
    /// 在演示授权页上点「允许」或「拒绝」
    private func answer(_ button: String, _ name: String) {
        tap("auth.connect")
        let ok = app.webViews.buttons[button].firstMatch
        XCTAssertTrue(ok.waitForExistence(timeout: 20), "登录页没有打开")
        pause(0.5)
        shot(name)
        ok.tap()
    }

    /// 日程撞上 → 改时间 → 打电话。中间先拒绝一次授权
    func testCalendarAndCall() {
        send("看看我明天有什么安排")
        tap("card.connect.button")
        pause(0.8)
        shot("walk-01-sheet")
        answer("拒绝", "walk-02-login")
        pause(2)
        shot("walk-03-refused")
        XCTAssertTrue(app.buttons["auth.connect"].isEnabled, "拒绝以后应该还能再连")
        answer("允许", "walk-04-login")
        see("上午两件会撞上")
        pause(1)
        shot("walk-05-agenda")
        tap("reply.0")
        pause(1.5)
        shot("walk-06-approve")
        tap("card.approval.confirm")
        see("我打个电话过去")
        tap("card.connect.button")
        pause(0.8)
        shot("walk-07-phone")
        tap("auth.connect")
        pause(1.5)
        shot("walk-08-call")
        tap("card.call.dial")
        pause(4)
        shot("walk-09-live")
        see("诊所也同意了", 30)
        pause(1)
        shot("walk-10-done")
    }

    /// 头一次允许通知：已经定好的那条也要响，App 退到后台照样响。
    /// 名字排在别的提醒用例前面，这样系统还没问过
    func testFirstReminderRings() async throws {
        try await call("POST", "/v1/reminders", ["text": "给阳台的花浇水", "at": (Date().timeIntervalSince1970 + 40) * 1000])
        app.buttons["header.menu"].tap()
        tap("menu.upcoming")
        see("给阳台的花浇水")
        let board = XCUIApplication(bundleIdentifier: "com.apple.springboard")
        let allow = board.buttons.matching(NSPredicate(format: "label IN {'允许', 'Allow'}")).firstMatch
        XCTAssertTrue(allow.waitForExistence(timeout: 10), "没有问能不能发通知")
        shot("walk-ring-0")
        allow.tap()
        pause(1.5)
        XCUIDevice.shared.press(.home)
        let rang = board.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS '给阳台的花浇水'")).firstMatch
        XCTAssertTrue(rang.waitForExistence(timeout: 50), "到点了没有响")
        shot("walk-ring-1")
        app.activate()
    }

    /// 选店 → 数量 → 去 Grab
    func testOrder() {
        send("给我点个食物")
        see("海边便利店")
        pause(1)
        shot("walk-order-1")
        app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'card.choices.'")).firstMatch.tap()
        pause(2)
        shot("walk-order-2")
        tap("card.basket.confirm")
        XCTAssertTrue(app.buttons["card.handoff.open"].waitForExistence(timeout: 15))
        pause(1)
        shot("walk-order-3")
    }

    /// 发邮件 → 撤回 → 再发
    func testMailUndo() {
        send("看看我的邮件")
        tap("card.connect.button")
        answer("允许", "walk-mail-0")
        see("要紧的有两封")
        tap("reply.0")
        tap("card.approval.confirm")
        tap("card.approval.undo", 4)
        XCTAssertTrue(app.buttons["card.approval.confirm"].waitForExistence(timeout: 5), "撤回后应该还能再发")
        pause(0.6)
        shot("walk-mail-1-undone")
        tap("card.approval.confirm")
        see("发出去了", 20)
        pause(0.6)
        shot("walk-mail-2-sent")
    }

    /// 设提醒 → 在「即将发生」里看到；发文件 → 点开看；配对的设备 → 取消
    func testReminderFileAndDevices() async throws {
        send("明早 9:30 提醒我去看牙医")
        see("定好了")
        pause(0.8)
        shot("walk-remind-1")
        app.buttons["header.menu"].tap()
        tap("menu.upcoming")
        see("去看牙医")
        pause(0.6)
        shot("walk-remind-2")
        leave(app)

        let f = try await call("POST", "/v1/files?name=notes.txt&mime=text/plain", raw: Data("牙医：明天 11:00\n地址：海边路 8 号".utf8))
        try await call("POST", "/v1/messages", ["text": "看看这个", "files": [f["id"]!]])
        let chip = app.buttons.matching(NSPredicate(format: "label CONTAINS 'notes.txt'")).firstMatch
        XCTAssertTrue(chip.waitForExistence(timeout: 10), "文件没有显示在对话里")
        pause(2)
        // 后面还有回复，文件可能滚到顶栏下面去了
        for _ in 0..<4 where chip.frame.minY < 180 {
            app.swipeDown()
            pause(0.6)
        }
        shot("walk-file-1")
        chip.tap()
        pause(2.5)
        shot("walk-file-2")
        XCTAssertFalse(app.buttons["header.menu"].isHittable, "文件没有打开")
        // 标题也是个按钮，最右边那个才是关闭
        let bar = app.navigationBars.buttons.allElementsBoundByIndex.filter { $0.isHittable }
        bar.max { $0.frame.maxX < $1.frame.maxX }?.tap()
        pause(1)
        XCTAssertTrue(app.buttons["header.menu"].isHittable, "预览没有关上")

        let code = try await call("POST", "/v1/pair/code")
        try await call("POST", "/v1/pair", ["code": code["code"]!, "device": "旧手机"])
        app.buttons["header.menu"].tap()
        tap("menu.settings")
        let row = app.buttons["配对过的设备"].firstMatch
        for _ in 0..<4 where !row.isHittable {
            app.swipeUp()
            pause(0.4)
        }
        row.tap()
        see("旧手机", 8)
        pause(0.6)
        shot("walk-devices-1")
        app.buttons["取消配对 旧手机"].tap()
        pause(0.8)
        shot("walk-devices-2")
        app.buttons.matching(NSPredicate(format: "label == '取消配对'")).allElementsBoundByIndex.last { $0.isHittable }?.tap()
        let gone = app.staticTexts["旧手机"].firstMatch
        let end = Date().addingTimeInterval(6)
        while gone.exists, Date() < end { pause(0.2) }
        XCTAssertFalse(gone.exists, "取消以后应该不在了")
        let left = try await call("GET", "/v1/devices")
        XCTAssertFalse((left["devices"] as? [JSON] ?? []).contains { $0["name"] as? String == "旧手机" })
    }
}
