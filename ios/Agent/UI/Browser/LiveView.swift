import SwiftUI

/// 实时画面：看它在自己的浏览器里操作，随时可以接过来自己弄
struct LiveView: View {
    @Environment(AgentStore.self) private var store
    @Environment(Shell.self) private var shell
    @Environment(\.scenePhase) private var phase
    @Environment(\.displayScale) private var scale
    @Environment(\.verticalSizeClass) private var height
    let door: Shell.Door

    private enum Typing: Equatable {
        /// 网页里光标所在的那一格
        case field(LivePage.Focus)
        case address
        /// 不知道光标在哪：打好了一次送过去
        case loose
    }

    @State private var live = Live()
    @State private var begun = false
    @State private var typing: Typing?
    /// 换了一格就加一
    @State private var turn = 0
    /// 刚点了网页、点了「下一项」：在这之前来的光标变化算换了一格，字从头来
    @State private var fresh = Date.distantPast
    @State private var took = 0
    @State private var hint = false
    @State private var finished = false
    @State private var asksClose = false

    /// 不算键盘时，安全区里有多大
    @State private var full = CGSize.zero
    /// 顶栏的底边、提示条的底边、底下那条的上沿
    @State private var bar: CGFloat = 0
    @State private var head: CGFloat = 0
    @State private var foot: CGFloat = 0
    @State private var dock: CGFloat = 52
    /// 网页已经按多大排好。`room` 稳下来、真的变了才跟：换键盘时它会抖一下
    @State private var placed = CGSize.zero

    private var low: Bool { height == .compact }

    private var width: CGFloat { max(0, full.width - 12) }
    /// 现在能看到网页的地方
    private var area: CGRect { CGRect(x: 6, y: head + 8, width: width, height: max(40, foot - head - 16)) }
    /// 网页排成这么大。键盘和提示条不算，不然网页会跟着变来变去
    private var room: CGSize { CGSize(width: width, height: max(0, full.height - bar - 16 - (low ? 0 : dock))) }

    /// 从哪张卡片来的就看哪张；那张办完了，看现在正在办的
    private var cardID: Item.ID? {
        store.browserCard(door.item)?.isOver == false ? door.item : store.browser.itemId
    }
    private var card: BrowserCard? { store.browserCard(cardID) }

    var body: some View {
        moving
            .task(id: took) {
                guard took > 0 else { return }
                hint = true
                try? await Task.sleep(for: .seconds(1.6))
                if !Task.isCancelled { hint = false }
            }
            .onDisappear {
                live.pause()
                // 没有它在办的事，走的时候就还给它
                if live.mine, card == nil { store.giveBack() }
            }
            .alert("网页在问", isPresented: Binding(get: { live.mine && live.page.dialog != nil }, set: { _ in }), presenting: live.page.dialog) { _ in
                Button("取消", role: .cancel) { live.answer(false) }
                Button("确定") { live.answer(true) }
            } message: { d in
                Text(d.message)
            }
            .confirmationDialog("关掉浏览器？", isPresented: $asksClose, titleVisibility: .visible) {
                Button("关掉", role: .destructive) {
                    // 先断开画面，不然一重连它又打开了
                    live.pause()
                    store.closeBrowser()
                    shell.live = nil
                }
            } message: {
                Text("网站的登录都还在。")
            }
    }

    /// 跟着网页、卡片和前后台变
    private var moving: some View {
        layers
            .animation(Motion.morph, value: typing)
            .animation(Motion.morph, value: card?.block)
            .animation(Motion.morph, value: finished)
            .animation(Motion.calm, value: hint)
            // 量好了再开始；横过来时等转完，网页再换大小
            .task(id: room) {
                try? await Task.sleep(for: .milliseconds(begun ? 350 : 40))
                guard !Task.isCancelled, room != placed, bar > 0, room.width > 100, room.height > 60 else { return }
                placed = room
                live.room = room
                if begun { live.resize() } else { begin() }
            }
            .onChange(of: phase) { _, now in
                if now == .background { live.pause() } else if now == .active { live.resume() }
            }
            .onChange(of: store.browser.open) { _, now in
                if !now { live.gone() }
            }
            .onChange(of: live.page.focus) { old, now in focused(old, now) }
            .onChange(of: live.mine) { _, now in
                if !now { typing = nil }
            }
            .onChange(of: card) { old, now in passed(old, now) }
            // 卡片挪到对话最下面去了，还是跟着它
            .onChange(of: store.moved) { _, moved in
                if let id = door.item, let now = moved.first(where: { $0.value == id })?.key { shell.live?.item = now }
            }
    }

    private var layers: some View {
        ZStack(alignment: .top) {
            Palette.background.ignoresSafeArea()
            LiveScreen(live: live, mine: live.mine, dim: live.phase != .on, area: area, room: placed, tap: tapped)
                .onGeometryChange(for: CGSize.self) { $0.size } action: { full = $0 }
                .ignoresSafeArea(.keyboard, edges: .bottom)
            state
            bars
        }
        .coordinateSpace(.named("live"))
        .toasts(below: 60)
        .tint(Palette.accentText)
        .interactiveDismissDisabled()
        .accessibilityAction(.escape) { shell.live = nil }
        .sensoryFeedback(.impact(weight: .light), trigger: live.mine) { _, now in now }
        .sensoryFeedback(.success, trigger: finished) { _, now in now }
    }

    /// 浮在画面上的：顶上两条、底下一条
    private var bars: some View {
        VStack(spacing: 8) {
            VStack(spacing: 8) {
                top.onGeometryChange(for: CGFloat.self) { $0.frame(in: .named("live")).maxY } action: { bar = $0 }
                prompt
            }
            .onGeometryChange(for: CGFloat.self) { $0.frame(in: .named("live")).maxY } action: { head = $0 }
            Spacer(minLength: 0)
            if hint {
                Text("你来操作了")
                    .font(.subheadline.weight(.medium))
                    .foregroundStyle(Palette.text)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 10)
                    .floating(Capsule(), solid: Palette.namePill, interactive: false)
                    .transition(.opacity)
                    .allowsHitTesting(false)
            }
            ZStack(alignment: .bottom) { bottom }
                .frame(maxWidth: .infinity)
                .onGeometryChange(for: CGFloat.self) { $0.frame(in: .named("live")).minY } action: { foot = $0 }
        }
        .padding(.horizontal, 12)
        .padding(.bottom, typing == nil ? 0 : 8)
    }

    // MARK: - 上面

    private var top: some View {
        GlassEffectContainer(spacing: 4) {
            HStack(spacing: 8) {
                Button { shell.live = nil } label: { round("xmark") }
                    .buttonStyle(.plain)
                    .accessibilityLabel("关闭")
                    .accessibilityIdentifier("live.close")
                site
                if low {
                    control
                } else if typing != nil {
                    // 底下是打字的，交还挪到这里，一直都在
                    handover.transition(.opacity)
                }
                more
            }
        }
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .padding(.top, low ? 8 : 0)
    }

    private func round(_ symbol: String) -> some View {
        Image(systemName: symbol)
            .font(.system(size: 17, weight: .medium))
            .foregroundStyle(Palette.text)
            .frame(width: 44, height: 44)
            .floating(Circle(), solid: Palette.glassButton)
            .contentShape(.circle)
    }

    private var site: some View {
        Button {
            if !live.mine { take() }
            typing = .address
            turn += 1
        } label: {
            HStack(spacing: 6) {
                if live.page.loading { ProgressView().controlSize(.mini).tint(Palette.textSecondary) }
                Text(live.page.site.isEmpty ? "网址" : live.page.site).font(.subheadline).foregroundStyle(Palette.text).lineLimit(1).truncationMode(.middle)
            }
            .padding(.horizontal, 14)
            .frame(maxWidth: .infinity, minHeight: 44)
            .floating(Capsule(), solid: Palette.glassButton)
        }
        .buttonStyle(.plain)
        .accessibilityHint("改网址")
        .accessibilityIdentifier("live.site")
    }

    private var more: some View {
        Menu {
            Section {
                Button("刷新", systemImage: "arrow.clockwise") { live.send(.reload) }
                Button("后退", systemImage: "chevron.left") { live.send(.back) }
                Button("前进", systemImage: "chevron.right") { live.send(.forward) }
            }
            .disabled(!live.mine)
            if live.page.tabs.count > 1 {
                Section("标签页") {
                    ForEach(live.page.tabs) { t in
                        Button { live.send(.tab(t.id)) } label: {
                            if t.on { Label(t.title, systemImage: "checkmark") } else { Text(t.title) }
                        }
                    }
                    if let on = live.page.tabs.first(where: { $0.on }) {
                        Button("关掉这一页", systemImage: "xmark") { live.send(.close(on.id)) }
                    }
                }
                .disabled(!live.mine)
            }
            Section {
                Button("关掉浏览器", systemImage: "power", role: .destructive) { asksClose = true }
            }
        } label: {
            round("ellipsis")
        }
        .menuOrder(.fixed)
        .buttonStyle(.plain)
        .accessibilityLabel("更多")
        .accessibilityIdentifier("live.more")
    }

    /// 要你做什么。登录好了、验证码过了，就说一声再自己收起来
    @ViewBuilder private var prompt: some View {
        if finished {
            Label("好了，它接着做", systemImage: "checkmark.circle.fill")
                .font(.subheadline.weight(.medium))
                .foregroundStyle(Palette.text, Palette.success)
                .padding(.horizontal, 16)
                .padding(.vertical, 12)
                .floating(Capsule(), solid: Palette.namePill, interactive: false)
                .transition(.opacity)
                .accessibilityIdentifier("live.done")
        } else if let block = card?.block, let id = cardID, !(low && typing != nil) {
            PromptBar(id: id, block: block, mine: live.mine, brief: typing != nil).transition(.opacity)
        }
    }

    // MARK: - 下面

    @ViewBuilder private var bottom: some View {
        if let typing {
            InputBar(focus: field(typing), turn: turn, button: button(typing), typed: typed, go: go) { self.typing = nil }
                .transition(.opacity)
        } else if !low {
            control
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { dock = $0 }
                .transition(.opacity)
        }
    }

    private var who: String {
        if live.mine { return "你在操作" }
        return card?.status == .blocked ? "在等你" : "它在操作"
    }

    /// 谁在操作，和换人的按钮
    private var control: some View {
        HStack(spacing: 8) {
            HStack(spacing: 8) {
                Circle().fill(live.mine ? Palette.accent : Palette.link).frame(width: 8, height: 8)
                Text(who).font(.subheadline).foregroundStyle(Palette.text).lineLimit(1).contentTransition(.opacity)
            }
            .accessibilityElement(children: .combine)
            if !low { Spacer(minLength: 8) }
            if live.mine {
                Button {
                    if let f = live.page.focus { typing = .field(f) } else { typing = .loose }
                    turn += 1
                } label: {
                    Image(systemName: "keyboard").font(.system(size: 18)).foregroundStyle(Palette.text).frame(width: 44, height: 44).contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("键盘")
                .accessibilityIdentifier("live.keyboard")
                .transition(.opacity)
            }
            handover
        }
        .padding(.leading, 18)
        .padding(.trailing, low ? 4 : 6)
        .frame(minHeight: low ? 44 : 52)
        .floating(Capsule(), solid: Palette.glassButton, interactive: false)
        .dynamicTypeSize(...DynamicTypeSize.accessibility1)
        .fixedSize(horizontal: low, vertical: false)
    }

    private var handover: some View {
        Button(live.mine ? "交还给它" : "接管") {
            if live.mine {
                typing = nil
                live.control(false)
            } else {
                take()
            }
        }
        .buttonStyle(PillStyle(kind: .strong, wide: false, height: low ? 36 : 40))
        .accessibilityIdentifier("live.control")
    }

    // MARK: - 没有画面的时候

    @ViewBuilder private var state: some View {
        switch live.phase {
        case .on: EmptyView()
        case .opening: waiting("正在打开")
        case .lost: waiting("正在重新连接")
        case .closed:
            cover { EmptyPage(symbol: "globe", title: "浏览器关了", text: "网站的登录都还在。", action: "重新打开") { live.reopen() } }
        case let .failed(why):
            cover {
                switch why.code {
                case "demo":
                    EmptyPage(symbol: "globe", title: "演示模式里没有浏览器", text: "接上 AI 就能用。", action: "接上 AI") { shell.leaveLive(for: .ai) }
                case "no_browser":
                    EmptyPage(symbol: "globe", title: "还没有 Chrome", text: "在装服务器的电脑上装好 Chrome，再回来。", action: "再试一次") { live.reopen() }
                default:
                    EmptyPage(symbol: "globe", title: "打不开", text: why.message, action: "再试一次") { live.reopen() }
                }
            }
        }
    }

    private func waiting(_ text: String) -> some View {
        VStack(spacing: 12) {
            ProgressView()
            Text(text).font(.subheadline).foregroundStyle(Palette.text)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .allowsHitTesting(false)
        .transition(.opacity)
        .accessibilityElement(children: .combine)
    }

    private func cover<Content: View>(@ViewBuilder _ content: () -> Content) -> some View {
        content()
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background { Palette.background.ignoresSafeArea() }
            .transition(.opacity)
    }

    // MARK: - 做事

    private func begin() {
        begun = true
        // 从菜单里打开、浏览器又关着：就是你自己要用，直接输网址
        let own = door.item == nil && !store.browser.open
        live.start(store, side: max(full.width, full.height), scale: scale, takes: door.takes || own)
        if own {
            typing = .address
            turn += 1
        }
    }

    private func take() {
        finished = false
        live.control(true)
        took += 1
        announce("你来操作了")
    }

    private func tapped(_ p: CGPoint) {
        finished = false
        // 这一下只是接管，不点进网页
        guard live.mine else { return take() }
        if typing == .address || typing == .loose { typing = nil }
        live.send(.click(p))
        fresh = Date.now + 0.8
        guard typing == nil, live.page.focus != nil else { return }
        // 又点了同一格：网页没有变化，不会来消息，键盘要自己叫出来
        Task {
            try? await Task.sleep(for: .milliseconds(500))
            if typing == nil, live.mine, let f = live.page.focus {
                typing = .field(f)
                turn += 1
            }
        }
    }

    /// 网页里的光标换了地方
    private func focused(_ old: LivePage.Focus?, _ now: LivePage.Focus?) {
        // 服务器正在替你填验证码，不用出键盘
        guard live.mine, typing != .address, typing != .loose, card?.block?.isSending != true else { return }
        guard let now else {
            typing = nil
            return
        }
        // 还是那一格，只是字变了：正在打的不动它，收起来的键盘也不再出来
        if let old, old.kind == now.kind, old.label == now.label, Date.now > fresh { return }
        fresh = .distantPast
        typing = .field(now)
        turn += 1
    }

    /// 登录成功、验证码通过，服务器会自动交还给它
    private func passed(_ old: BrowserCard?, _ now: BrowserCard?) {
        guard old?.block != nil, let now, now.block == nil, now.status == .working || now.status == .done else { return }
        finished = true
        typing = nil
        announce("好了，它接着做")
        Task {
            try? await Task.sleep(for: .seconds(1.5))
            // 你又点了画面，就不走
            if finished, shell.live?.id == door.id { shell.live = nil }
        }
    }

    // MARK: - 打字

    private func field(_ t: Typing) -> LivePage.Focus {
        switch t {
        case let .field(f): f
        case .address: LivePage.Focus(kind: .url, label: "网址", value: live.page.url.hasPrefix("http") ? live.page.url : "")
        case .loose: LivePage.Focus()
        }
    }

    private func button(_ t: Typing) -> String {
        switch t {
        case .address: "打开"
        case .loose: "输入"
        case let .field(f):
            switch f.kind {
            case .search: "搜索"
            case .password, .code, .multi: "完成"
            default: "下一项"
            }
        }
    }

    private func typed(_ s: String) {
        fresh = .distantPast
        if case .field? = typing { live.send(.fill(s, go: false)) }
    }

    private func go(_ s: String) {
        switch typing {
        case let .field(f)?:
            // 多行的按回车是换行或者发出去，这里只管填
            if f.kind == .multi {
                live.send(.fill(s, go: false))
                typing = nil
            } else {
                live.send(.fill(s, go: true))
                fresh = Date.now + 3
            }
        case .address?:
            typing = nil
            // 不像网址的，服务器会去搜
            let url = s.trimmingCharacters(in: .whitespacesAndNewlines)
            if !url.isEmpty { live.send(.goto(url)) }
        case .loose?:
            live.send(s.isEmpty ? .key("Enter") : .text(s))
            turn += 1
        case nil: break
        }
    }
}

/// 画面上面的一条：要你做什么，验证码也能在这里填
private struct PromptBar: View {
    @Environment(AgentStore.self) private var store
    let id: Item.ID
    let block: BrowserCard.Block
    let mine: Bool
    /// 正在往网页里打字：只留一句话
    let brief: Bool

    private var hint: String? {
        if mine, block.kind == .captcha { return "滑块要按住一会儿再拖" }
        return block.hint
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(block.title).font(.subheadline.weight(.semibold)).foregroundStyle(Palette.text)
                    if let hint, !brief { Text(hint).font(.footnote).foregroundStyle(Palette.textSecondary) }
                }
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityElement(children: .combine)
                Spacer(minLength: 8)
                if block.kind != .code, !brief {
                    Button("好了") { store.act(id, .resume) }
                        .buttonStyle(PillStyle(wide: false))
                        .disabled(store.acting.contains(id))
                        .accessibilityIdentifier("live.resume")
                }
            }
            if let error = block.error { ProblemLine(text: error) }
            if block.kind == .code, !brief { CodeEntry(id: id, block: block) }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 12)
        .frame(maxWidth: 560)
        .floating(RoundedRectangle(cornerRadius: 22, style: .continuous), solid: Palette.namePill, interactive: false)
        .dynamicTypeSize(...DynamicTypeSize.accessibility1)
    }
}
