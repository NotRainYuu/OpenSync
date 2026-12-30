import SwiftUI

/// 界面自己的状态：开着哪一页、菜单开没开、哪条建议回答正在飞。和服务器有关的都在 AgentStore
@MainActor @Observable
final class Shell {
    enum Page: String, CaseIterable, Identifiable {
        case connectors, upcoming, activity, browser, memory, settings
        var id: Self { self }

        /// 在底部标签栏上的几页，排在「对话」后面。浏览器和设置不在里面，还是弹出来
        static let tabs: [Page] = [.connectors, .upcoming, .activity, .memory]

        var title: String {
            switch self {
            case .connectors: "连接器"
            case .upcoming: "即将发生"
            case .activity: "活动"
            case .browser: "浏览器"
            case .memory: "记忆"
            case .settings: "设置"
            }
        }

        var symbol: String {
            switch self {
            case .connectors: "powerplug"
            case .upcoming: "bell"
            case .activity: "clock.arrow.circlepath"
            case .browser: "globe"
            case .memory: "bookmark"
            case .settings: "gearshape"
            }
        }
    }

    enum Sheet: Identifiable, Equatable {
        case page(Page)
        case ai
        case persona
        /// 授权抽屉：连接器 id，和这次非要不可的那种权限
        case auth(String, need: String? = nil)
        case reminder(String)
        case pair(PairLink)
        case web(URL)
        case image(String)

        var id: String {
            switch self {
            case let .page(p): "page-\(p.rawValue)"
            case .ai: "ai"
            case .persona: "persona"
            case let .auth(c, _): "auth-\(c)"
            case let .reminder(r): "reminder-\(r)"
            case let .pair(l): "pair-\(l.address)-\(l.code)"
            case let .web(u): u.absoluteString
            case let .image(p): p
            }
        }
    }

    /// 实时画面：从哪张卡片打开的，是不是一打开就由你操作
    struct Door: Identifiable, Equatable {
        let id = UUID()
        var item: Item.ID?
        var takes = false
    }

    struct PairLink: Equatable {
        var address = ""
        var code = ""
    }

    /// 点了建议回答：key 对应那一行，after 是点的时候对话里的最后一条
    struct Flight: Equatable {
        var text: String
        var key: String
        var after: Item.ID?
    }

    var sheet: Sheet?
    /// 开着的实时画面
    var live: Door?
    var menu = false
    /// 标签栏停在哪一页，没有就是对话
    private(set) var tab: Page?
    /// 又点了一次正开着的那一页：回到它的第一层
    private(set) var again = 0
    var flight: Flight?
    /// 打开配对链接时带来的地址和配对码
    var pairLink = PairLink()
    /// 从「活动」跳过来时亮一下的那一条
    var highlight: Item.ID?
    /// 翻到上面去了，看不见最新的一条
    var away = false
    /// 正在走授权流程的连接器
    var connecting: Set<String> = []
    /// 顶部头像和名字占的高度，对话要从它下面开始
    var headerHeight: CGFloat = 98

    /// 出现过「正在输入」的位置。下一条消息沿用那个气泡，三个点直接长成文字
    @ObservationIgnored var typedAfter: Set<Item.ID> = []
    /// 浏览器卡片各在哪一行。卡片挪到最下面时还用原来那一行，看起来就是同一张挪过去
    @ObservationIgnored var browserRows: [Item.ID: String] = [:]

    func open(_ s: Sheet) {
        if case .page(.browser) = s { return openLive() }
        if case let .page(p) = s, Page.tabs.contains(p) { return go(p) }
        if menu { withAnimation(Motion.menu) { menu = false } }
        sheet = s
    }

    /// 切到标签栏上的一页，不给就是回到对话。盖在上面的都收起来
    func go(_ p: Page?) {
        if menu { withAnimation(Motion.menu) { menu = false } }
        sheet = nil
        live = nil
        if tab == p { again += 1 } else { withAnimation(Motion.morph) { tab = p } }
    }

    func openLive(_ item: Item.ID? = nil, takes: Bool = false) {
        if menu { withAnimation(Motion.menu) { menu = false } }
        live = Door(item: item, takes: takes)
    }

    /// 从实时画面去别的页：等它收下去，不然新的一页弹不出来
    func leaveLive(for s: Sheet) {
        live = nil
        Task {
            try? await Task.sleep(for: .milliseconds(700))
            open(s)
        }
    }
}

extension EnvironmentValues {
    /// 对话内容栏的宽度
    @Entry var column: CGFloat = 370
    /// 安全区里能用的高度（键盘弹出时不变小）
    @Entry var roomHeight: CGFloat = 760
    /// 内容离安全区底边要让出多少给标签栏
    @Entry var dock: CGFloat = 2
    /// 这一页是标签栏切过来的，不是弹出来的
    @Entry var inTab = false
    /// 小图长大成实时画面，两头靠它对上
    @Entry var zoom: Namespace.ID? = nil
}

/// 实时画面从这里长出来
struct ZoomSource: ViewModifier {
    @Environment(\.zoom) private var zoom
    let id: String
    func body(content: Content) -> some View {
        if let zoom { content.matchedTransitionSource(id: id, in: zoom) } else { content }
    }
}

/// 实时画面自己。「减弱动态效果」时不长大，用系统平常的样子
struct ZoomIn: ViewModifier {
    @Environment(\.accessibilityReduceMotion) private var calm
    let from: String?
    let zoom: Namespace.ID
    func body(content: Content) -> some View {
        if let from, !calm { content.navigationTransition(.zoom(sourceID: from, in: zoom)) } else { content }
    }
}

/// 状态变化告诉读屏
@MainActor
func announce(_ text: String) {
    AccessibilityNotification.Announcement(text).post()
}
