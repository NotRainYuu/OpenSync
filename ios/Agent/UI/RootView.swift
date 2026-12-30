import SwiftUI

struct RootView: View {
    @Environment(AgentStore.self) private var store
    @Environment(\.accessibilityReduceMotion) private var calm
    @State private var shell = Shell()
    @State private var recheck: Recheck?
    @Namespace private var zoom

    private var unpaired: Bool { store.link == .unpaired }

    var body: some View {
        @Bindable var shell = shell
        ZStack {
            Palette.background.ignoresSafeArea()
            if unpaired {
                PairView().transition(.opacity)
            } else {
                MainView().transition(.opacity)
            }
        }
        .animation(Motion.calm, value: unpaired)
        .sheet(item: $shell.sheet) { SheetView(sheet: $0) }
        .fullScreenCover(item: $shell.live) { door in
            LiveView(door: door).modifier(ZoomIn(from: door.item, zoom: zoom))
        }
        .environment(\.zoom, zoom)
        .environment(shell)
        #if DEBUG
        .modifier(CalmForTests())
        #endif
        // 「减弱动态效果」：所有弹簧换成 0.2 秒淡入淡出
        .transaction { t in
            if calm, t.animation != nil { t.animation = Motion.calm }
        }
        .onAppear { if recheck == nil { recheck = Recheck(store) } }
        // 和服务器断开以后，开着的那一页已经没有东西可管了
        .onChange(of: unpaired) { _, gone in if gone { shell.go(nil) } }
        // 正看着最新的一条就不用弹，已经在眼前了
        .onChange(of: store.notice) { _, n in
            if let n, shell.sheet != nil || shell.live != nil || shell.tab != nil || shell.away { store.toast = n }
        }
        .task(id: store.toast?.id) {
            guard let t = store.toast else { return }
            announce(t.text)
            try? await Task.sleep(for: .seconds(t.item == nil ? 4 : 6))
            if !Task.isCancelled, store.toast?.id == t.id { store.toast = nil }
        }
        .sensoryFeedback(trigger: store.toast) { _, t -> SensoryFeedback? in
            guard let t else { return nil }
            if t.isError { return .error }
            return t.item == nil ? .success : .impact(weight: .light)
        }
        .onOpenURL { url in
            guard let l = API.parsePairLink(url.absoluteString) else { return }
            // 只填好，不自动连：链接可能是别人发来的，要你自己点「连接」
            let link = Shell.PairLink(address: l.url, code: l.code)
            shell.pairLink = link
            if !unpaired { shell.open(.pair(link)) }
        }
    }
}

#if DEBUG
/// 界面测试用：带上 -calm YES 启动，就当系统打开了「减弱动态效果」和「降低透明度」
private struct CalmForTests: ViewModifier {
    func body(content: Content) -> some View {
        if UserDefaults.standard.bool(forKey: "calm") {
            content.environment(\._accessibilityReduceMotion, true).environment(\._accessibilityReduceTransparency, true)
        } else {
            content
        }
    }
}
#endif

private struct MainView: View {
    @Environment(AgentStore.self) private var store
    @Environment(Shell.self) private var shell
    @Environment(\.verticalSizeClass) private var height
    @State private var room: CGFloat = 0
    /// 底下那条横线占的安全区
    @State private var home: CGFloat = 34
    /// 键盘上来了，标签栏让开。跟着键盘变，不跟着光标：光标先到，对话会先往下沉一截
    @State private var raised = false

    private var low: Bool { height == .compact }
    /// 横屏时对话本来就矮，标签栏不占它的地方，左上角的菜单里都有
    private var docked: Bool { store.ready && (shell.tab != nil || !low) }

    var body: some View {
        ZStack {
            // 不拆掉，切回来还在原来的位置；藏起来以后读屏也不会念到
            chat.opacity(shell.tab == nil ? 1 : 0).allowsHitTesting(shell.tab == nil).accessibilityHidden(shell.tab != nil)
            if let p = shell.tab {
                TabPage(page: p).id("\(p.rawValue)-\(shell.again)").transition(.opacity)
            }
        }
        .environment(\.dock, raised ? 10 : docked ? TabStrip.room(home: home, low: low) : 2)
        .overlay {
            VStack(spacing: 0) {
                Spacer(minLength: 0)
                if docked, !raised {
                    TabStrip(low: low).padding(.bottom, TabStrip.lift(low) - home).transition(.opacity)
                }
            }
            .ignoresSafeArea(.keyboard, edges: .bottom)
        }
        .toasts(below: shell.tab == nil ? shell.headerHeight + 8 : 56)
    }

    private var chat: some View {
        GeometryReader { geo in
            ZStack(alignment: .top) {
                if store.ready {
                    ChatView()
                } else {
                    WaitingView().safeAreaInset(edge: .top, spacing: 0) { TopBar() }
                }
                if shell.menu {
                    Color.clear
                        .contentShape(.rect)
                        .ignoresSafeArea()
                        .onTapGesture { withAnimation(Motion.menu) { shell.menu = false } }
                        .accessibilityHidden(true)
                }
                if shell.tab == nil { MenuButton() }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
            .environment(\.column, min(geo.size.width - Metric.edge * 2, Metric.column))
            .environment(\.roomHeight, room == 0 ? geo.size.height : room)
            .onChange(of: geo.size, initial: true) { old, new in
                // 键盘弹出时高度会变小，宽度不变，这时不跟着改
                if new.height > room || new.width != old.width { room = new.height }
                let up = room - new.height > 120
                if up != raised { withAnimation(Motion.keyboard) { raised = up } }
            }
            .onChange(of: geo.safeAreaInsets.bottom, initial: true) { _, b in
                // 键盘也算在安全区里，那不是底边
                if b < 60 { home = b }
            }
        }
    }
}

/// 已经配对、还没拿到对话
private struct WaitingView: View {
    @Environment(AgentStore.self) private var store
    @State private var asks = false

    var body: some View {
        VStack(spacing: 16) {
            // 重试时原因和按钮都留着，不然每次只露出来一下
            if let why = store.trouble {
                Image(systemName: "wifi.slash").font(.title).foregroundStyle(Palette.textSecondary).accessibilityHidden(true)
                Text(why).font(.body).foregroundStyle(Palette.text).multilineTextAlignment(.center)
                Button {
                    store.stop()
                    store.start()
                } label: {
                    HStack(spacing: 8) {
                        if store.link == .connecting { ProgressView().controlSize(.small).tint(Palette.userText) }
                        Text("现在重试")
                    }
                }
                .buttonStyle(PillStyle(kind: .strong, wide: false, height: 44))
                Button("换一台服务器") { asks = true }.buttonStyle(QuietTextStyle())
            } else {
                ProgressView()
                Text("正在连接你的服务器").font(.subheadline).foregroundStyle(Palette.textSecondary)
            }
        }
        .padding(32)
        .frame(maxWidth: 420, maxHeight: .infinity)
        .frame(maxWidth: .infinity)
        .confirmationDialog("换一台服务器？", isPresented: $asks, titleVisibility: .visible) {
            Button("断开这台", role: .destructive) { store.unpair() }
        } message: {
            Text("对话都留在那边，以后还能连回去。")
        }
    }
}

// MARK: - 弹出的页面

struct SheetView: View {
    @Environment(AgentStore.self) private var store
    let sheet: Shell.Sheet

    var body: some View {
        switch sheet {
        case let .page(p): PageStack { PageRoot(page: p) }
        case .ai: PageStack { AIPage() }
        case .persona: PageStack { PersonaPage() }
        case let .auth(id, need): AuthSheet(id: id, need: need)
        case let .reminder(id): ReminderEditor(existing: store.reminder(id))
        case let .pair(link): PageStack { PairView(link: link, replacing: true) }
        case let .web(url): SafariView(url: url).ignoresSafeArea()
        case let .image(path): ImageViewer(path: path)
        }
    }
}

private struct PageRoot: View {
    let page: Shell.Page
    var body: some View {
        switch page {
        case .connectors: ConnectorsPage()
        case .upcoming: UpcomingPage()
        case .activity: ActivityPage()
        // 浏览器不在这里，它是全屏的实时画面
        case .browser: EmptyView()
        case .memory: MemoryPage()
        case .settings: SettingsPage()
        }
    }
}

/// 标签栏切过来的一页
private struct TabPage: View {
    let page: Shell.Page
    var body: some View {
        NavigationStack { PageRoot(page: page) }
            .tint(Palette.accentText)
            .background(Palette.background)
            .environment(\.inTab, true)
    }
}

struct PageStack<Content: View>: View {
    @ViewBuilder var content: Content
    var body: some View {
        NavigationStack { content }
            .toasts(below: 56)
            .tint(Palette.accentText)
            .presentationBackground(Palette.background)
            .presentationDragIndicator(.visible)
    }
}

extension View {
    /// 各页共用的样子：标题、底色；弹出来的右上角有关闭，标签栏上的给标签栏让出地方。
    /// root 是标签栏上那几页的第一层，标题写大
    func page(_ title: String, root: Bool = false) -> some View { modifier(PageChrome(title: title, root: root)) }

    /// 列表里的一行：实色，不是玻璃
    func rowStyle() -> some View {
        listRowBackground(Palette.bubble).listRowSeparatorTint(Palette.hairline)
    }

    func toasts(below: CGFloat) -> some View { modifier(Toasts(below: below)) }
}

private struct PageChrome: ViewModifier {
    @Environment(Shell.self) private var shell
    @Environment(\.inTab) private var inTab
    @Environment(\.dock) private var dock
    var title: String
    var root: Bool

    func body(content: Content) -> some View {
        let page = content
            .scrollContentBackground(.hidden)
            .background(Palette.background)
            .navigationTitle(title)
        if inTab {
            page
                .navigationBarTitleDisplayMode(root ? .large : .inline)
                .safeAreaBar(edge: .bottom, spacing: 0) { Color.clear.frame(height: dock).allowsHitTesting(false) }
        } else {
            page
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .topBarTrailing) {
                        Button { shell.sheet = nil } label: { Image(systemName: "xmark") }
                            .tint(Palette.text)
                            .accessibilityLabel("关闭")
                            .accessibilityIdentifier("page.close")
                    }
                }
        }
    }
}

/// 只管画。计时、读出来、震一下都在 RootView 里：对话和弹出来的页面会同时有这一层
private struct Toasts: ViewModifier {
    @Environment(AgentStore.self) private var store
    @Environment(Shell.self) private var shell
    @Environment(\.accessibilityReduceMotion) private var calm
    var below: CGFloat

    func body(content: Content) -> some View {
        content
            .overlay(alignment: .top) {
                if let t = store.toast {
                    Button {
                        store.toast = nil
                        guard let item = t.item else { return }
                        shell.go(nil)
                        store.focusedItem = item
                    } label: {
                        Label {
                            Text(t.text).foregroundStyle(Palette.text).multilineTextAlignment(.leading).lineLimit(4)
                        } icon: {
                            Image(systemName: t.isError ? "exclamationmark.circle.fill" : t.item == nil ? "checkmark.circle.fill" : "bubble.left.fill")
                                .foregroundStyle(t.isError ? Palette.danger : t.item == nil ? Palette.success : Palette.accentText)
                        }
                        .font(.subheadline)
                        .padding(.horizontal, 16)
                        .padding(.vertical, 12)
                        .floating(RoundedRectangle(cornerRadius: 22, style: .continuous), solid: Palette.namePill)
                    }
                    .buttonStyle(.plain)
                    .accessibilityHint(t.item == nil ? "" : "跳到对话里那一条")
                    .accessibilityIdentifier("toast")
                    // 和系统通知一样，往上一推就收走
                    .simultaneousGesture(DragGesture(minimumDistance: 12).onEnded { if $0.translation.height < 0 { store.toast = nil } })
                    .padding(.horizontal, 24)
                    .padding(.top, below)
                    .transition(calm ? AnyTransition.opacity : AnyTransition.move(edge: .top).combined(with: .opacity))
                    .id(t.id)
                }
            }
            .animation(Motion.morph, value: store.toast)
    }
}
