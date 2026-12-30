import XCTest

/// 用样例数据逐页截图，不联网
@MainActor
final class PreviewShots: XCTestCase {
    override func setUp() async throws {
        continueAfterFailure = true
        XCUIDevice.shared.appearance = .dark
        XCUIDevice.shared.orientation = .portrait
    }

    private func launch(_ more: [String] = []) -> XCUIApplication {
        let app = XCUIApplication()
        app.launchArguments = ["-preview", "YES"] + more
        app.launch()
        XCTAssertTrue(app.buttons["header.menu"].waitForExistence(timeout: 20))
        pause(0.6)
        return app
    }

    override func tearDown() async throws { Live.off() }

    /// 在列表上拖，不碰输入框和键盘
    private func drag(_ app: XCUIApplication, from: CGFloat, to: CGFloat, _ v: XCUIGestureVelocity = .default) {
        let o = app.coordinate(withNormalizedOffset: .zero)
        o.withOffset(CGVector(dx: 12, dy: from)).press(forDuration: 0.02, thenDragTo: o.withOffset(CGVector(dx: 12, dy: to)), withVelocity: v, thenHoldForDuration: 0)
    }

    /// 点最上面那一层里写着这几个字的一行
    private func tap(_ app: XCUIApplication, _ text: String) {
        app.buttons.containing(NSPredicate(format: "label CONTAINS %@", text)).allElementsBoundByIndex.last { $0.isHittable }?.tap()
        pause(1)
    }

    private func close(_ app: XCUIApplication) { leave(app) }

    func testChat() {
        let app = launch()
        shot("chat-0-bottom")
        Live.on()
        app.textFields["composer.field"].firstMatch.tap()
        burst("keyboard", 8, every: 0.2)
        Live.off()
        pause(3)
        shot("chat-1-keyboard")
        app.typeText("明天的牙医改到下午行吗")
        pause(0.4)
        shot("chat-2-typed")
        app.typeText("\n第二行\n第三行\n第四行")
        pause(0.4)
        shot("chat-3-multiline")
        XCTAssertLessThan(app.buttons["reply.2"].frame.maxY, app.textViews["composer.field"].exists ? app.textViews["composer.field"].frame.minY : app.textFields["composer.field"].frame.minY, "输入框长高以后挡住了最后一条")
        // 往下拖过键盘，键盘跟着手收起来
        drag(app, from: 250, to: 860)
        pause(1)
        shot("chat-4-dismissed")
        XCTAssertFalse(app.keyboards.firstMatch.exists, "拖列表没有收起键盘")
        for n in 1...7 {
            drag(app, from: 220, to: 720, .slow)
            pause(0.7)
            shot("chat-up-\(n)")
        }
        app.buttons["chat.toBottom"].tap()
        pause(1)
        shot("tobottom")
        XCTAssertFalse(app.buttons["chat.toBottom"].exists, "到底以后按钮还在")
        // 长按气泡能复制
        app.staticTexts.containing(NSPredicate(format: "label CONTAINS '想买点什么'")).firstMatch.press(forDuration: 1.2)
        pause(0.6)
        shot("copy-menu")
    }

    /// 打开「减弱动态效果」和「降低透明度」
    func testCalm() {
        let app = launch(["-calm", "YES"])
        shot("calm-0")
        app.buttons["header.menu"].tap()
        pause(0.5)
        shot("calm-menu")
        app.buttons["header.menu"].tap()
        pause(0.5)
        app.buttons["reply.1"].tap()
        pause(0.6)
        shot("calm-reply")
    }

    func testMenuAndReply() {
        let app = launch()
        let reply = app.buttons["reply.1"]
        XCTAssertTrue(reply.exists)
        Live.on()
        reply.tap()
        burst("reply", 14, every: 0.18)
        pause(4)
        shot("reply-end")
        XCTAssertFalse(app.buttons["chat.toBottom"].exists, "在底部时不该有回到最新的按钮")
        app.buttons["header.menu"].tap()
        burst("menu", 14, every: 0.18)
        pause(4)
        shot("menu-open")
        app.buttons["header.menu"].tap()
        burst("menu-close", 10, every: 0.18)
        Live.off()
        pause(3)
        XCTAssertFalse(app.buttons["menu.connectors"].exists, "菜单没有关上")
        app.buttons["composer.plus"].firstMatch.tap()
        pause(0.8)
        shot("plus-menu")
    }

    private func pages(_ app: XCUIApplication, _ tag: String) {
        for p in ["connectors", "upcoming", "activity", "memory", "settings"] {
            app.buttons["header.menu"].tap()
            pause(0.6)
            app.buttons["menu.\(p)"].tap()
            pause(1)
            shot("page-\(p)\(tag)")
            close(app)
        }
    }

    func testPages() {
        let app = launch()
        pages(app, "")
        app.buttons["header.connect"].tap()
        pause(1)
        app.buttons["connector.gmail"].firstMatch.tap()
        pause(0.8)
        shot("detail-gmail")
        app.swipeUp()
        pause(0.5)
        shot("detail-gmail-2")
        close(app)
        app.buttons["header.connect"].tap()
        pause(0.8)
        XCTAssertTrue(app.buttons["tab.connectors"].isSelected, "从别的页回到对话以后，点「连接」没有反应")
        app.swipeUp()
        pause(0.5)
        shot("page-connectors-2")
        app.swipeUp()
        pause(0.5)
        shot("page-connectors-3")
        close(app)
        app.buttons["header.name"].tap()
        pause(1)
        shot("page-persona")
        close(app)
        app.buttons["接上 AI"].firstMatch.tap()
        pause(1)
        shot("page-ai")
        app.swipeUp()
        pause(0.5)
        shot("page-ai-2")
        close(app)
    }

    /// 底部的标签栏：点了就到那一页；最后一行不被它挡住；再点一下回到第一层；写字时让开
    func testTabs() {
        let app = launch()
        let bar = app.buttons["tab.chat"]
        XCTAssertTrue(bar.isSelected)
        let field = app.textFields["composer.field"].firstMatch
        XCTAssertLessThan(field.frame.maxY, bar.frame.minY, "输入框和标签栏叠在一起了")
        app.swipeDown()
        pause(0.6)
        shot("tab-before")
        XCTAssertTrue(app.buttons["回到最新"].exists)
        for p in ["upcoming", "activity", "memory", "connectors"] {
            app.buttons["tab.\(p)"].tap()
            pause(0.8)
            shot("tab-\(p)")
            XCTAssertTrue(app.buttons["tab.\(p)"].isSelected, p)
            for id in ["header.menu", "header.name", "header.connect", "reply.0", "composer.plus", "回到最新", "接上 AI"] {
                XCTAssertFalse(app.buttons[id].exists, "对话的 \(id) 还在读屏的顺序里")
            }
        }
        let add = app.buttons["connectors.add"]
        for _ in 0..<6 { app.swipeUp(velocity: .fast) }
        pause(0.8)
        shot("tab-connectors-end")
        XCTAssertLessThan(add.frame.maxY, bar.frame.minY, "最后一行被标签栏挡住了")
        add.tap()
        pause(0.8)
        shot("tab-pushed")
        app.buttons["tab.connectors"].tap()
        pause(0.8)
        XCTAssertTrue(app.buttons["connector.gmail"].firstMatch.exists, "再点一下没有回到第一层")
        XCUIDevice.shared.orientation = .landscapeLeft
        pause(1.5)
        shot("tab-landscape")
        XCUIDevice.shared.orientation = .portrait
        pause(1.2)
        bar.tap()
        pause(0.6)
        shot("tab-back")
        field.tap()
        pause(1.5)
        shot("tab-typing")
        XCTAssertFalse(bar.exists, "写字时标签栏没有让开")
        // 键盘开着就换页：键盘要收，标签栏要回来，打了一半的字还在
        app.typeText("留着")
        app.buttons["header.menu"].tap()
        pause(0.6)
        app.buttons["menu.memory"].tap()
        pause(1.2)
        shot("tab-from-typing")
        XCTAssertEqual(app.keyboards.count, 0, "换了页键盘还开着")
        XCTAssertTrue(bar.isHittable, "换了页标签栏没有回来")
        bar.tap()
        pause(0.8)
        shot("tab-kept")
        XCTAssertEqual(field.value as? String, "留着")
    }

    func testSheets() {
        let app = launch()
        app.swipeDown(velocity: .slow)
        pause(0.6)
        let connect = app.buttons.matching(identifier: "card.connect.button").allElementsBoundByIndex.last { $0.isHittable }
        connect?.tap()
        pause(1)
        shot("auth-notion")
        app.swipeDown(velocity: .fast)
        pause(0.8)
        app.buttons["header.connect"].tap()
        pause(0.8)
        app.swipeUp()
        pause(0.4)
        let github = app.buttons["connector.github"].firstMatch
        for _ in 0..<3 where !github.isHittable {
            app.swipeUp()
            pause(0.4)
        }
        if github.isHittable { github.tap() }
        pause(0.8)
        shot("detail-github")
        app.buttons["connector.connect"].firstMatch.tap()
        pause(1)
        shot("auth-github")
    }

    func testLight() {
        XCUIDevice.shared.appearance = .light
        let app = launch()
        shot("light-chat-0")
        for n in 1...4 {
            drag(app, from: 220, to: 720, .slow)
            pause(0.6)
            shot("light-chat-\(n)")
        }
        app.buttons["header.menu"].tap()
        pause(0.8)
        shot("light-menu")
        app.buttons["header.menu"].tap()
        pause(0.5)
        pages(app, "-light")
        XCUIDevice.shared.appearance = .dark
    }

    func testBigType() {
        let app = launch(["-UIPreferredContentSizeCategoryName", "UICTContentSizeCategoryAccessibilityXXXL"])
        shot("big-0")
        for n in 1...9 {
            app.swipeDown(velocity: .slow)
            pause(0.6)
            shot("big-\(n)")
        }
        app.buttons["header.menu"].tap()
        pause(0.8)
        shot("big-menu")
        app.buttons["menu.connectors"].tap()
        pause(1)
        shot("big-connectors")
        close(app)
        app.buttons["header.menu"].tap()
        pause(0.6)
        app.buttons["menu.upcoming"].tap()
        pause(1)
        shot("big-upcoming")
    }

    func testLandscape() {
        let app = launch()
        XCUIDevice.shared.orientation = .landscapeLeft
        pause(1.5)
        shot("landscape-0")
        app.swipeDown(velocity: .slow)
        pause(0.6)
        shot("landscape-1")
        app.buttons["header.menu"].tap()
        pause(0.8)
        shot("landscape-menu")
        XCUIDevice.shared.orientation = .portrait
    }

    /// 从活动跳回对话里那一条
    func testJump() {
        let app = launch()
        app.buttons["header.menu"].tap()
        pause(0.6)
        app.buttons["menu.activity"].tap()
        pause(0.8)
        app.staticTexts["打给微笑牙科"].firstMatch.tap()
        burst("jump", 9, every: 0.1)
        pause(1)
        shot("jump-end")
    }

    /// 往上翻，直到它在屏幕中间
    private func bring(_ app: XCUIApplication, _ e: XCUIElement) {
        for _ in 0..<8 where !e.isHittable {
            drag(app, from: 230, to: 690, .slow)
            pause(0.4)
        }
        let y = e.frame.midY
        if e.isHittable, abs(420 - y) > 50 { drag(app, from: 350, to: 350 + 420 - y, .slow) }
        pause(0.4)
    }

    /// 它的浏览器：几种卡片；实时画面从只看、接管到往网页里打字；验证码直接在卡片上填
    func testBrowser() {
        let app = launch()
        let look = app.buttons["看它操作"].firstMatch
        bring(app, look)
        shot("browser-cards-1")
        Live.on(slow: false)
        look.tap()
        burst("browser-zoom", 5)
        Live.off()
        pause(1)
        shot("browser-watching")
        let page = app.descendants(matching: .any)["live.picture"].firstMatch
        XCTAssertTrue(page.exists, "没有打开实时画面")
        page.tap()
        pause(0.7)
        shot("browser-taken")
        XCTAssertEqual(app.buttons["live.control"].firstMatch.label, "交还给它", "点了画面没有接管")
        XCTAssertFalse(app.keyboards.firstMatch.exists, "接管的那一下点进网页里了")
        page.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.25)).tap()
        XCTAssertTrue(app.textFields["live.field"].firstMatch.waitForExistence(timeout: 3), "点了网页里的输入框，键盘没有出来")
        pause(0.6)
        app.typeText("me@example.com")
        pause(0.6)
        shot("browser-typing")
        app.buttons["live.go"].firstMatch.tap()
        pause(0.8)
        shot("browser-password")
        XCTAssertTrue(app.secureTextFields["live.field"].firstMatch.exists, "跳到密码那一格，字没有藏起来")
        app.buttons["live.control"].firstMatch.tap()
        pause(0.8)
        shot("browser-given-back")
        app.buttons["live.close"].firstMatch.tap()
        pause(1)

        let code = app.textFields["browser.code"].firstMatch
        bring(app, code)
        shot("browser-cards-2")
        app.buttons["打开浏览器"].firstMatch.tap()
        pause(1.2)
        shot("browser-prompt")
        XCUIDevice.shared.orientation = .landscapeLeft
        pause(1.5)
        shot("browser-landscape")
        XCUIDevice.shared.orientation = .portrait
        pause(1.5)
        app.buttons["live.close"].firstMatch.tap()
        pause(1)
        code.tap()
        pause(1)
        app.typeText("482913")
        pause(0.4)
        shot("browser-code")
        XCTAssertTrue(app.buttons["browser.fill"].firstMatch.isEnabled)
        XCUIDevice.shared.appearance = .light
        pause(1)
        shot("browser-code-light")
    }

    /// 从相册选一张，看缩略图和发出去的样子
    func testPhoto() {
        let app = launch()
        app.buttons["composer.plus"].firstMatch.tap()
        pause(0.6)
        app.buttons["照片"].firstMatch.tap()
        pause(3)
        shot("photo-picker")
        let o = app.coordinate(withNormalizedOffset: .zero)
        o.withOffset(CGVector(dx: 66, dy: 420)).tap()
        pause(1)
        shot("photo-picked")
        for name in ["添加", "完成", "Add", "Done"] where app.buttons[name].firstMatch.exists {
            app.buttons[name].firstMatch.tap()
            break
        }
        pause(2)
        shot("photo-thumb")
        if app.buttons["composer.send"].exists { app.buttons["composer.send"].tap() }
        pause(1.2)
        shot("photo-sent")
        XCTAssertTrue(app.images.matching(NSPredicate(format: "label BEGINSWITH '图片'")).firstMatch.exists, "发出去的照片没有显示")
    }

    /// 设置里的下一级页面、改提醒、改记忆、自己加服务
    func testEditors() {
        let app = launch()
        func menu(_ p: String) {
            app.buttons["header.menu"].tap()
            pause(0.6)
            app.buttons["menu.\(p)"].tap()
            pause(0.9)
        }
        menu("settings")
        for (label, name) in [("主动找你", "page-proactive"), ("推送", "page-push")] {
            app.buttons.containing(NSPredicate(format: "label BEGINSWITH %@", label)).firstMatch.tap()
            pause(0.8)
            shot(name)
            app.navigationBars.buttons.firstMatch.tap()
            pause(0.6)
        }
        close(app)
        menu("upcoming")
        tap(app, "该出门去看牙医了")
        shot("edit-reminder")
        app.buttons["关闭"].firstMatch.tap()
        pause(0.6)
        close(app)
        menu("memory")
        tap(app, "不吃香菜")
        shot("edit-memory")
        app.buttons["关闭"].firstMatch.tap()
        pause(0.6)
        close(app)
        menu("connectors")
        app.searchFields.firstMatch.tap()
        app.typeText("git")
        pause(0.8)
        shot("connectors-search")
        app.buttons["connectors.add"].tap()
        pause(0.8)
        shot("add-service")
    }

    /// 配对链接打开时：已经配过的，弹出一页填好但不自动连
    func testPairLink() {
        let app = launch()
        app.open(URL(string: "agent://pair?url=http://192.168.1.5:8787&code=123456")!)
        pause(2)
        shot("pair-link")
        XCTAssertEqual(app.textFields["pair.address"].value as? String, "http://192.168.1.5:8787")
    }

    /// 配过对，但是服务器一直连不上
    func testUnreachable() {
        let app = XCUIApplication()
        app.launchArguments = ["-server", "http://127.0.0.1:9", "-token", "t"]
        app.launch()
        XCTAssertTrue(app.buttons["现在重试"].waitForExistence(timeout: 20))
        pause(0.5)
        shot("unreachable")
    }

    func testPair() {
        let app = XCUIApplication()
        app.launch()
        XCTAssertTrue(app.buttons["pair.go"].waitForExistence(timeout: 20))
        pause(0.5)
        shot("pair-0")
        app.textFields["pair.address"].tap()
        app.typeText("127.0.0.1:9")
        app.textFields["pair.code"].tap()
        app.typeText("123456")
        shot("pair-1")
        app.buttons["pair.go"].tap()
        pause(2)
        shot("pair-2-error")
    }
}
