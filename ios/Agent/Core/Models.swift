import Foundation

// 与 server/src/protocol.ts 一一对应。遇到不认识的内容跳过，不让整个界面打不开。

typealias Millis = Double

extension Date {
    init(ms: Millis) { self.init(timeIntervalSince1970: ms / 1000) }
    var ms: Millis { (timeIntervalSince1970 * 1000).rounded() }
}

// MARK: - 连接器

enum ConnectorStatus: String, Codable { case off, connecting, on, expired }

struct Scope: Codable, Identifiable, Hashable {
    var id: String
    var label: String
    var kind: String
    var required: Bool?
    var isRequired: Bool { required ?? false }
    var isWrite: Bool { kind == "write" }
}

struct SetupField: Codable, Identifiable, Hashable {
    var id: String
    var label: String
    var placeholder: String?
    var secret: Bool?
    var optional: Bool?
    var value: String?
}

struct SetupLink: Codable, Hashable {
    var label: String
    var url: String
}

struct ConnectorSetup: Codable, Hashable {
    var steps: [String]
    var link: SetupLink?
    var fields: [SetupField]
}

struct Connector: Codable, Identifiable, Hashable {
    var id: String
    var name: String
    var category: String
    var blurb: String
    /// "brand:gmail" 对应资源里的 brand-gmail；"symbol:mail" 用系统图标
    var icon: String
    var can: [String]
    var cannot: String?
    var scopes: [Scope]
    var route: String
    var auth: String
    var setup: ConnectorSetup?
    var event: String?
    var status: ConnectorStatus
    var granted: [String]
    var ask: String
    var events: Bool
    var since: Millis?
    var account: String?
    var error: String?
    var custom: Bool?

    var isHandoff: Bool { route == "handoff" }
    var usesLoginPage: Bool { auth == "oauth" }
    var isCustom: Bool { custom ?? false }
}

// MARK: - 卡片

struct CardRow: Codable, Hashable {
    var label: String
    var value: String
    var was: String?
}

struct ConnectCard: Codable, Equatable {
    enum Status: String, Codable { case idle, connecting, on, expired, declined, failed }
    var connectorId: String
    var status: Status
    var then: String
    var error: String?
    var alternatives: [String]?
    /// 缺的那种权限：read 或 write。已经连着、只是没给这个权限时也会弹卡片
    var need: String?
}

struct ApprovalCard: Codable, Equatable {
    enum Status: String, Codable { case waiting, sending, done, denied, failed }
    var connectorId: String?
    var title: String
    var rows: [CardRow]
    var body: String?
    var editable: Bool?
    var confirm: String
    var deny: String
    var done: String
    var always: String?
    var danger: Bool?
    var status: Status
    var auto: Bool?
    var undoUntil: Millis?
    var error: String?
    /// 确定没做成，可以照原样再做一次
    var retry: Bool?
    /// 现在能不能点：在等你点头，或者没做成但可以再试
    var isOpen: Bool { status == .waiting || (status == .failed && retry == true) }
}

struct ProgressCard: Codable, Equatable {
    struct Step: Codable, Identifiable, Equatable {
        enum State: String, Codable { case doing, done, failed }
        var id: String
        var label: String
        var state: State
        var connectorId: String?
    }
    var steps: [Step]
    var done: Bool
    var stopped: Bool?
}

struct AgendaCard: Codable, Equatable {
    struct Entry: Codable, Identifiable, Equatable {
        var id: String
        var start: Millis
        var end: Millis
        var allDay: Bool?
        var title: String
        var note: String?
        var clash: Bool?
    }
    var title: String
    var items: [Entry]
}

struct ChoicesCard: Codable, Equatable {
    struct Option: Codable, Identifiable, Equatable {
        var id: String
        var title: String
        var meta: [String]
        var tag: String?
    }
    var title: String
    var options: [Option]
    var picked: String?
}

struct BasketCard: Codable, Equatable {
    struct Line: Codable, Identifiable, Equatable {
        var id: String
        var name: String
        var price: Double
        var qty: Int
        var note: String?
    }
    var title: String
    var currency: String
    var items: [Line]
    var fee: Double
    var confirm: String
    /// editing 或 confirmed
    var status: String

    var isEditing: Bool { status == "editing" }
    var total: Double { items.reduce(fee) { $0 + $1.price * Double($1.qty) } }
}

struct HandoffCard: Codable, Equatable {
    var connectorId: String
    var title: String
    var note: String
    var button: String
    var url: String
    var fallbackUrl: String?
    var opened: Bool?
}

struct ReminderCard: Codable, Equatable { var reminderId: String }

struct SourcesCard: Codable, Equatable {
    struct Source: Codable, Hashable {
        var title: String
        var url: String
        var site: String
    }
    var items: [Source]
}

struct CallCard: Codable, Equatable {
    enum Status: String, Codable { case waiting, denied, dialing, live, ended, failed }
    struct Share: Codable, Identifiable, Equatable {
        var id: String
        var label: String
        var value: String
        var on: Bool
    }
    struct Line: Codable, Equatable {
        /// ai 或 them
        var who: String
        var text: String
    }
    var name: String
    var number: String
    var purpose: String
    var shares: [Share]
    var status: Status
    var startedAt: Millis?
    var endedAt: Millis?
    var lines: [Line]
    var result: String?
    var cut: Bool?
    var simulated: Bool?
}

/// 它在自己的浏览器里办事
struct BrowserCard: Decodable, Equatable {
    enum Status: String, Decodable {
        /// working 它在操作；blocked 停下来等你；user 你在操作；done 办完了；stopped 中途停了
        case working, blocked, user, done, stopped
        init(from decoder: Decoder) throws {
            self = Status(rawValue: try decoder.singleValueContainer().decode(String.self)) ?? .working
        }
    }
    struct Block: Decodable, Equatable {
        enum Kind: String, Decodable {
            /// code 填验证码；login 登录；captcha 人机验证；confirm 在别的设备上点确认；other 别的只有你能做的
            case code, login, captcha, confirm, other
            init(from decoder: Decoder) throws {
                self = Kind(rawValue: try decoder.singleValueContainer().decode(String.self)) ?? .other
            }
        }
        var kind: Kind
        var title: String
        var hint: String?
        var error: String?
        /// 验证码正在填进网页
        var sending: Bool?
        var isSending: Bool { sending ?? false }
    }
    var title: String
    var site: String
    var url: String
    /// 现在这一步
    var step: String?
    /// 网页的小图，换一张就换地址
    var shot: String?
    var status: Status
    var block: Block?

    var isOver: Bool { status == .done || status == .stopped }
}

enum Card: Equatable {
    case connect(ConnectCard)
    case approval(ApprovalCard)
    case progress(ProgressCard)
    case agenda(AgendaCard)
    case choices(ChoicesCard)
    case basket(BasketCard)
    case handoff(HandoffCard)
    case reminder(ReminderCard)
    case sources(SourcesCard)
    case call(CallCard)
    case browser(BrowserCard)
    case unknown(String)
}

extension Card: Decodable {
    private enum Key: String, CodingKey { case type }
    init(from decoder: Decoder) throws {
        let type = try decoder.container(keyedBy: Key.self).decode(String.self, forKey: .type)
        switch type {
        case "connect": self = .connect(try ConnectCard(from: decoder))
        case "approval": self = .approval(try ApprovalCard(from: decoder))
        case "progress": self = .progress(try ProgressCard(from: decoder))
        case "agenda": self = .agenda(try AgendaCard(from: decoder))
        case "choices": self = .choices(try ChoicesCard(from: decoder))
        case "basket": self = .basket(try BasketCard(from: decoder))
        case "handoff": self = .handoff(try HandoffCard(from: decoder))
        case "reminder": self = .reminder(try ReminderCard(from: decoder))
        case "sources": self = .sources(try SourcesCard(from: decoder))
        case "call": self = .call(try CallCard(from: decoder))
        case "browser": self = .browser(try BrowserCard(from: decoder))
        default: self = .unknown(type)
        }
    }
}

// MARK: - 对话

struct FileRef: Codable, Identifiable, Hashable {
    var id: String
    var name: String
    var mime: String
    var size: Int
    var url: String
    var isImage: Bool { mime.hasPrefix("image/") }
}

struct ItemEvent: Decodable, Equatable {
    var label: String
    var connectorId: String?
}

struct ItemError: Decodable, Equatable {
    var code: String
    /// settings 去设置；retry 重试；none 没有按钮
    var action: String
}

struct Item: Decodable, Identifiable, Equatable {
    enum Kind: String, Decodable { case user, agent, card }
    var id: String
    var at: Millis
    var kind: Kind
    var text: String?
    var files: [FileRef]?
    var streaming: Bool?
    var replies: [String]?
    var event: ItemEvent?
    var error: ItemError?
    var card: Card?

    var body: String { text ?? "" }
    var isStreaming: Bool { streaming ?? false }
    var isMine: Bool { kind == .user }
}

struct RunState: Decodable, Equatable {
    enum Phase: String, Decodable { case idle, thinking, tool, writing, waiting }
    var state: Phase = .idle
    var label: String?
    var waitingItemId: String?
    var isBusy: Bool { state == .thinking || state == .tool || state == .writing }
}

enum CardAction: Equatable {
    case declined
    case approve(body: String?, always: Bool)
    case deny
    case undo
    case pick(String)
    case qty(id: String, Int)
    case confirm
    case opened
    case share(id: String, on: Bool)
    case call
    case hangup
    case code(String)
    case resume
    case skip

    var json: [String: Any] {
        switch self {
        case .declined: ["type": "declined"]
        case let .approve(body, always):
            body.map { ["type": "approve", "body": $0, "always": always] } ?? ["type": "approve", "always": always]
        case .deny: ["type": "deny"]
        case .undo: ["type": "undo"]
        case let .pick(id): ["type": "pick", "id": id]
        case let .qty(id, qty): ["type": "qty", "id": id, "qty": qty]
        case .confirm: ["type": "confirm"]
        case .opened: ["type": "opened"]
        case let .share(id, on): ["type": "share", "id": id, "on": on]
        case .call: ["type": "call"]
        case .hangup: ["type": "hangup"]
        case let .code(code): ["type": "code", "code": code]
        case .resume: ["type": "resume"]
        case .skip: ["type": "skip"]
        }
    }
}

// MARK: - 其他

struct Reminder: Decodable, Identifiable, Equatable {
    enum Kind: String, Decodable { case time, task, watch, event }
    enum Repeat: String, Decodable, CaseIterable { case daily, weekdays, weekly, monthly }
    var id: String
    var text: String
    var kind: Kind
    var at: Millis
    var `repeat`: Repeat?
    var when: String?
    /// 到时候要它做的事，和标题不一样时才有
    var task: String?
    /// 每月几号。小月没有 31 号时，at 落在月底，下个月再回到 31 号
    var day: Int?
    /// 盯不了的原因
    var problem: String?
    var connectorId: String?
    var paused: Bool?
    var done: Bool?

    var date: Date { Date(ms: at) }
    var isPaused: Bool { paused ?? false }
    var isDone: Bool { done ?? false }
}

/// 配对过的设备
struct Device: Decodable, Identifiable, Equatable {
    var id: String
    var name: String
    var at: Millis
    /// 就是现在这台
    var current: Bool?
}

struct Activity: Decodable, Identifiable, Equatable {
    var id: String
    var at: Millis
    /// read write call perm remind error
    var kind: String
    var title: String
    var detail: String?
    var connectorId: String?
    var itemId: String?
}

struct Memory: Decodable, Identifiable, Equatable {
    var id: String
    var text: String
    var from: String
    var at: Millis
}

struct Grant: Decodable, Identifiable, Equatable {
    var key: String
    var label: String
    var connectorId: String?
    var id: String { key }
}

struct Persona: Decodable, Equatable {
    var name = ""
    var avatar: String?
    var tone = ""
    var callMe = ""
}

struct Prefs: Decodable, Equatable {
    /// off important all
    var proactive = "important"
    var quiet = true
    var quietFrom = "23:00"
    var quietTo = "08:00"
    var timezone = ""
    var bark = ""
}

struct AiPreset: Decodable, Identifiable, Equatable {
    var id: String
    var name: String
    var api: String
    var baseUrl: String
    var models: [String]
    var needsKey: Bool
    var keyUrl: String?
    var note: String?
}

struct AiState: Decodable, Equatable {
    struct Failure: Decodable, Equatable {
        var code: String
        var message: String
    }
    var configured = false
    var preset = "demo"
    var name = ""
    var model = ""
    var baseUrl = ""
    var keyHint = ""
    /// none low high max
    var effort = "low"
    var presets: [AiPreset] = []
    var lastError: Failure?
}

struct AiTestResult: Decodable, Equatable {
    struct Check: Decodable, Equatable {
        var label: String
        var ok: Bool
        var detail: String?
    }
    var ok: Bool
    var message: String
    var ms: Double?
    var checks: [Check]
}

// MARK: - 它的浏览器

struct BrowserState: Decodable, Equatable {
    /// 服务器上有没有 Chrome
    var ready = true
    var open = false
    var url = ""
    var title = ""
    /// agent 或 user
    var control = "agent"
    /// 正在办的那张卡片
    var itemId: String?
}

/// 实时画面里的状态
struct LivePage: Decodable, Equatable {
    struct Tab: Decodable, Identifiable, Equatable {
        var id: String
        var title: String
        var on: Bool
    }
    /// 网页里光标所在的输入框
    struct Focus: Decodable, Equatable {
        enum Kind: String, Decodable {
            case text, password, code, email, tel, number, url, search, multi
            init(from decoder: Decoder) throws {
                self = Kind(rawValue: try decoder.singleValueContainer().decode(String.self)) ?? .text
            }
        }
        var kind = Kind.text
        var label = ""
        /// 密码不给，只能盲打
        var value: String?
    }
    /// 网页自己弹的确认框
    struct Dialog: Decodable, Equatable {
        var type: String
        var message: String
    }
    var url = ""
    var loading = false
    /// agent 或 user
    var control = "agent"
    var tabs: [Tab] = []
    var focus: Focus?
    var dialog: Dialog?

    init() {}

    private enum Key: String, CodingKey { case url, loading, control, tabs, focus, dialog }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Key.self)
        url = try c.decode(String.self, forKey: .url)
        loading = try c.decode(Bool.self, forKey: .loading)
        control = try c.decode(String.self, forKey: .control)
        tabs = c.list(.tabs)
        focus = try? c.decode(Focus.self, forKey: .focus)
        dialog = try? c.decode(Dialog.self, forKey: .dialog)
    }

    /// 顶上写的网站名
    var site: String {
        guard let host = URL(string: url)?.host() else { return "" }
        return host.hasPrefix("www.") ? String(host.dropFirst(4)) : host
    }
}

/// 你在画面上做的事。坐标是网页自己的
enum LiveEvent: Equatable {
    case click(CGPoint)
    case down(CGPoint)
    case move(CGPoint)
    case up(CGPoint)
    case wheel(CGPoint, dx: CGFloat, dy: CGFloat)
    case text(String)
    case key(String)
    case fill(String, go: Bool)
    case back, forward, reload
    case goto(String)
    case tab(String)
    case close(String)
    case dialog(Bool)

    var json: [String: Any] {
        switch self {
        case let .click(p): Self.at("click", p)
        case let .down(p): Self.at("down", p)
        case let .move(p): Self.at("move", p)
        case let .up(p): Self.at("up", p)
        case let .wheel(p, dx, dy): Self.at("wheel", p, ["dx": Double(dx), "dy": Double(dy)])
        case let .text(s): ["t": "text", "s": s]
        case let .key(k): ["t": "key", "k": k]
        case let .fill(s, go): ["t": "fill", "s": s, "go": go]
        case .back: ["t": "back"]
        case .forward: ["t": "forward"]
        case .reload: ["t": "reload"]
        case let .goto(url): ["t": "goto", "url": url]
        case let .tab(id): ["t": "tab", "id": id]
        case let .close(id): ["t": "close", "id": id]
        case let .dialog(ok): ["t": "dialog", "ok": ok]
        }
    }

    private static func at(_ t: String, _ p: CGPoint, _ more: [String: Any] = [:]) -> [String: Any] {
        more.merging(["t": t, "x": Double(p.x), "y": Double(p.y)]) { a, _ in a }
    }

    /// 滚动和拖动：一下子来很多，可以攒一小会儿
    var flows: Bool {
        switch self {
        case .wheel, .move: true
        default: false
        }
    }

    /// 还没发出去的两件事能不能并成一件
    func merged(_ next: LiveEvent) -> LiveEvent? {
        switch (self, next) {
        case let (.wheel(_, x, y), .wheel(p, dx, dy)): .wheel(p, dx: x + dx, dy: y + dy)
        case (.move, .move): next
        case (.fill(_, false), .fill): next
        default: nil
        }
    }
}

struct AgentState: Decodable {
    var seq = 0
    var now: Millis = 0
    var version = ""
    var demo = false
    var run = RunState()
    var items: [Item] = []
    var hasMore = false
    var connectors: [Connector] = []
    var reminders: [Reminder] = []
    var activities: [Activity] = []
    var memories: [Memory] = []
    var grants: [Grant] = []
    var persona = Persona()
    var prefs = Prefs()
    var ai = AiState()
    var browser = BrowserState()

    init() {}

    private enum Key: String, CodingKey {
        case seq, now, version, demo, run, items, hasMore, connectors, reminders, activities, memories, grants, persona, prefs, ai, browser
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Key.self)
        seq = try c.decode(Int.self, forKey: .seq)
        now = try c.decode(Millis.self, forKey: .now)
        version = try c.decode(String.self, forKey: .version)
        demo = try c.decode(Bool.self, forKey: .demo)
        run = try c.decode(RunState.self, forKey: .run)
        items = c.list(.items)
        hasMore = try c.decode(Bool.self, forKey: .hasMore)
        connectors = c.list(.connectors)
        reminders = c.list(.reminders)
        activities = c.list(.activities)
        memories = c.list(.memories)
        grants = c.list(.grants)
        persona = try c.decode(Persona.self, forKey: .persona)
        prefs = try c.decode(Prefs.self, forKey: .prefs)
        ai = try c.decode(AiState.self, forKey: .ai)
        // 旧的服务器没有这一项
        browser = (try? c.decode(BrowserState.self, forKey: .browser)) ?? BrowserState()
    }
}

private struct Skipped: Decodable {}

extension KeyedDecodingContainer {
    /// 逐个解码，读不懂的一条跳过，不影响其他的
    func list<T: Decodable>(_ key: Key) -> [T] {
        guard var c = try? nestedUnkeyedContainer(forKey: key) else { return [] }
        var out: [T] = []
        while !c.isAtEnd {
            if let v = try? c.decode(T.self) { out.append(v) } else if (try? c.decode(Skipped.self)) == nil { break }
        }
        return out
    }
}

struct ItemPage: Decodable {
    var items: [Item]
    var hasMore: Bool
    private enum Key: String, CodingKey { case items, hasMore }
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Key.self)
        items = c.list(.items)
        hasMore = try c.decode(Bool.self, forKey: .hasMore)
    }
}

/// 事件流里的一条
struct ServerEvent: Decodable {
    enum Body {
        case item(Item)
        case delta(id: String, text: String)
        case itemRemoved(String)
        case run(RunState)
        case connector(Connector)
        case connectorRemoved(String)
        case reminder(Reminder)
        case reminderRemoved(String)
        case activity(Activity)
        case memory(Memory)
        case memoryRemoved(String)
        case grants([Grant])
        case persona(Persona)
        case prefs(Prefs)
        case ai(AiState)
        case browser(BrowserState)
        case demo(Bool)
        case notify(title: String, body: String, itemId: String?)
        case reset
        case unknown
    }

    var seq: Int
    var body: Body

    private enum Key: String, CodingKey {
        case seq, type, item, id, text, run, connector, reminder, activity, memory, grants, persona, prefs, ai, browser, demo, title, body, itemId
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Key.self)
        seq = try c.decode(Int.self, forKey: .seq)
        let type = try c.decode(String.self, forKey: .type)
        func id() throws -> String { try c.decode(String.self, forKey: .id) }
        do {
            switch type {
            case "item": body = .item(try c.decode(Item.self, forKey: .item))
            case "delta": body = .delta(id: try id(), text: try c.decode(String.self, forKey: .text))
            case "itemRemoved": body = .itemRemoved(try id())
            case "run": body = .run(try c.decode(RunState.self, forKey: .run))
            case "connector": body = .connector(try c.decode(Connector.self, forKey: .connector))
            case "connectorRemoved": body = .connectorRemoved(try id())
            case "reminder": body = .reminder(try c.decode(Reminder.self, forKey: .reminder))
            case "reminderRemoved": body = .reminderRemoved(try id())
            case "activity": body = .activity(try c.decode(Activity.self, forKey: .activity))
            case "memory": body = .memory(try c.decode(Memory.self, forKey: .memory))
            case "memoryRemoved": body = .memoryRemoved(try id())
            case "grants": body = .grants(c.list(.grants))
            case "persona": body = .persona(try c.decode(Persona.self, forKey: .persona))
            case "prefs": body = .prefs(try c.decode(Prefs.self, forKey: .prefs))
            case "ai": body = .ai(try c.decode(AiState.self, forKey: .ai))
            case "browser": body = .browser(try c.decode(BrowserState.self, forKey: .browser))
            case "demo": body = .demo(try c.decode(Bool.self, forKey: .demo))
            case "notify":
                body = .notify(
                    title: try c.decode(String.self, forKey: .title),
                    body: try c.decode(String.self, forKey: .body),
                    itemId: try c.decodeIfPresent(String.self, forKey: .itemId))
            case "reset": body = .reset
            default: body = .unknown
            }
        } catch {
            body = .unknown
        }
    }
}

struct ConnectResult: Decodable {
    var ok: Bool
    var status: ConnectorStatus?
    var authUrl: String?
    var error: String?
    var field: String?
}
