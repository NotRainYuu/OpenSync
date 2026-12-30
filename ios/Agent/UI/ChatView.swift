import SwiftUI

/// 滚动时用到、但不需要触发重画的状态
@MainActor
private final class Follow {
    /// 停在底部，新内容来了要跟着走
    var pinned = true
    /// 手指正在拖，或者还在惯性滑动
    var dragging = false
    /// 正在播建议回答飞出去的动画
    var flying = false
    /// 光标在输入框里
    var typing = false
    /// 正在往上面加旧消息：看着的内容要原地不动
    var prepending = false
    var last: ScrollState?
    /// 系统的滚动视图。跟到底部直接移动它：内容变高是一帧一帧长的，SwiftUI 的 scrollTo 一次就要到位，
    /// 会被推回来，差一截
    weak var scroll: UIScrollView?
    /// 正在平滑地移过去，到这个时间为止
    private var gliding = Date.distantPast
    private var settling: Task<Void, Never>?

    /// 内容变高（矮）的每一帧都会来：在底部就贴着底部，看着旧消息时让看着的内容不动
    func resized(from old: CGFloat, to new: CGFloat) {
        guard let scroll, old != new else { return }
        if prepending {
            scroll.contentOffset.y += new - old
        } else if pinned, !dragging {
            let edge = scroll.adjustedContentInset
            let room = scroll.bounds.height - edge.bottom
            let was = max(-edge.top, old - room), y = max(-edge.top, new - room)
            if gliding < .now, abs(scroll.contentOffset.y - was) < 2 {
                scroll.contentOffset.y = y
            } else {
                glide(to: y, Motion.send)
            }
        }
    }

    private func glide(to y: CGFloat, _ animation: Animation) {
        guard let scroll, abs(scroll.contentOffset.y - y) > 0.5 else { return }
        gliding = .now + 0.45
        UIView.animate(UIAccessibility.isReduceMotionEnabled ? Motion.calm : animation) { scroll.contentOffset.y = y }
    }

    /// 移到某个位置，接下来几帧看一眼是不是还在那里
    func settle(_ animation: Animation, _ target: @escaping @MainActor () -> CGFloat?) {
        settling?.cancel()
        if let y = target() { glide(to: y, animation) }
        settling = Task { @MainActor [weak self] in
            for _ in 0..<6 {
                try? await Task.sleep(for: .milliseconds(16))
                guard !Task.isCancelled, let self, !self.dragging, let y = target() else { return }
                self.glide(to: y, animation)
            }
        }
    }

    /// 底部在哪。内容还在长高时先按现在的高度算
    var bottom: CGFloat? {
        guard let s = last, let scroll else { return nil }
        let size = scroll.contentSize.height
        return max(-s.top, (abs(size - s.content) < 1 ? s.content : size) - s.top - s.container)
    }
}

private struct ScrollState: Equatable {
    var offset: CGFloat
    var content: CGFloat
    var container: CGFloat
    var top: CGFloat
    var bottom: CGFloat
    /// 离顶上还有多远
    var above: CGFloat { offset + top }
    /// 离底下还有多远。container 是去掉上下两条栏以后的高度
    var below: CGFloat { content - offset - top - container }
}

struct ChatView: View {
    @Environment(AgentStore.self) private var store
    @Environment(Shell.self) private var shell
    @State private var follow = Follow()
    /// 从哪一条开始显示。消息很多时先只排最近的，往上翻再接着排
    @State private var first: Item.ID?
    @State private var showsJump = false
    @State private var loading = false
    @State private var sent = 0
    @Environment(\.accessibilityReduceMotion) private var calm
    @Namespace private var ns

    private static let batch = 60

    private var start: Int {
        first.flatMap { f in store.items.firstIndex { $0.id == f } } ?? max(0, store.items.count - Self.batch)
    }

    var body: some View {
        let start = start
        let rows = ChatRow.build(store, shell, from: start)
        ScrollViewReader { proxy in
            ScrollView {
                VStack(spacing: 0) {
                    if start > 0 || store.hasMore {
                        ProgressView().frame(height: 44).opacity(loading ? 1 : 0).accessibilityHidden(!loading)
                    }
                    if store.items.isEmpty, store.ai.configured || store.demo { EmptyChat { send($0, []) } }
                    ForEach(rows) { row in
                        RowView(row: row, ns: ns, reply: reply)
                            .equatable()
                            .transition(row.transition(calm))
                    }
                }
                .background { Keeper(follow: follow) }
                .padding(.horizontal, Metric.edge)
                .padding(.vertical, 8)
                .frame(maxWidth: Metric.column + Metric.edge * 2)
                .frame(maxWidth: .infinity)
                .transaction { t in
                    // store 用的是「发消息」的弹簧，从建议回答飞过来的换成它自己的
                    if follow.flying, t.animation == Motion.send { t.animation = Motion.reply }
                }
            }
            .defaultScrollAnchor(.bottom, for: .initialOffset)
            .defaultScrollAnchor(.top, for: .alignment)
            .defaultScrollAnchor(.top, for: .sizeChanges)
            .scrollDismissesKeyboard(.interactively)
            .scrollEdgeEffectStyle(.soft, for: .all)
            .onScrollPhaseChange { old, new in phaseChanged(old, new) }
            .onScrollGeometryChange(for: ScrollState.self) { g in
                ScrollState(
                    offset: g.contentOffset.y, content: g.contentSize.height, container: g.containerSize.height,
                    top: g.contentInsets.top, bottom: g.contentInsets.bottom)
            } action: { old, new in
                scrolled(old, new)
            }
            .overlay(alignment: .bottom) { jump }
            .safeAreaBar(edge: .top, spacing: 0) { TopBar() }
            .safeAreaBar(edge: .bottom, spacing: 0) {
                ComposerArea(send: send) { typing in follow.typing = typing }
            }
            .onChange(of: store.focusedItem) { _, id in
                if let id { Task { await reveal(id, proxy) } }
            }
        }
        .environment(\.openURL, OpenURLAction { open($0) })
        .onChange(of: store.items.count, initial: true) {
            if first == nil || !store.items.contains(where: { $0.id == first }) { first = store.items.suffix(Self.batch).first?.id }
        }
        .onChange(of: store.items.last?.id) { _, _ in arrived() }
        .onChange(of: showsJump, initial: true) { _, far in shell.away = far }
        .sensoryFeedback(.impact(weight: .light), trigger: sent)
    }

    // MARK: 发

    private func send(_ text: String, _ files: [AgentStore.Draft]) {
        follow.pinned = true
        store.send(text, files: files)
        sent += 1
    }

    /// 点了一条建议回答：记下是哪一行，新气泡就从那一行的位置开始
    private func reply(_ text: String, _ key: String) {
        guard !follow.flying else { return }
        follow.pinned = true
        // 「减弱动态效果」：不飞，直接淡入
        guard !calm else {
            store.send(text, fromReply: true)
            sent += 1
            return
        }
        follow.flying = true
        shell.flight = .init(text: text, key: key, after: store.items.last?.id)
        store.send(text, fromReply: true)
        sent += 1
        Task {
            try? await Task.sleep(for: .seconds(0.7))
            follow.flying = false
        }
    }

    /// 第一次在对话里设提醒时，问一次能不能发通知
    private func arrived() {
        guard case let .reminder(r)? = store.items.last?.card, store.reminder(r.reminderId)?.isDone != true else { return }
        Task { await store.allowNotifications() }
    }

    private func open(_ url: URL) -> OpenURLAction.Result {
        switch url.scheme?.lowercased() {
        case "http", "https":
            shell.open(.web(url))
            return .handled
        case "mailto", "tel": return .systemAction
        default: return .discarded
        }
    }

    // MARK: 滚动

    /// 停到底部。内容不满一屏时就停在顶上
    private func stick(_ animation: Animation) {
        follow.settle(animation) { follow.bottom }
    }

    private func phaseChanged(_ old: ScrollPhase, _ new: ScrollPhase) {
        switch new {
        case .interacting, .decelerating: follow.dragging = true
        case .animating:
            follow.dragging = false
            // 你点了状态栏回顶上，或者在跳到某一条：别再拉回底部
            if old == .idle { follow.pinned = false }
        default:
            let was = follow.dragging
            follow.dragging = false
            // 手松开、停下来时正好在底部附近，就重新跟上
            if was, follow.pinned { stick(Motion.morph) }
        }
    }

    private func scrolled(_ old: ScrollState, _ new: ScrollState) {
        follow.last = new
        if follow.dragging { follow.pinned = new.below < 50 }
        let far = !follow.pinned && new.below > 200
        if far != showsJump { withAnimation(Motion.morph) { showsJump = far } }
        if new.above < 500, follow.dragging || !follow.pinned { loadOlder() }

        let lifted = new.bottom != old.bottom || new.container != old.container
        // 内容变高由 Follow.resized 跟着，这里只管键盘和输入框变高
        guard lifted, !follow.dragging, !follow.prepending else { return }
        if follow.pinned {
            stick(Motion.keyboard)
        } else if follow.typing {
            // 不在底部时键盘弹出来，看着的那几行跟着往上走
            let y = max(-new.top, new.offset + new.bottom - old.bottom)
            follow.settle(Motion.keyboard) { y }
        }
    }

    private func loadOlder() {
        guard !loading, start > 0 || store.hasMore else { return }
        loading = true
        Task {
            if start == 0 { await store.loadOlder() }
            let next = store.items[max(0, start - Self.batch)...].first?.id
            if next != first {
                follow.prepending = true
                first = next
                try? await Task.sleep(for: .milliseconds(120))
                follow.prepending = false
            }
            // 刚加完歇一下，免得一口气把全部历史都翻出来
            try? await Task.sleep(for: .milliseconds(250))
            loading = false
        }
    }

    /// 跳到某一条并亮一下
    private func reveal(_ id: Item.ID, _ proxy: ScrollViewProxy) async {
        store.focusedItem = nil
        for _ in 0..<10 where store.item(id) == nil && store.hasMore { await store.loadOlder() }
        guard let i = store.items.firstIndex(where: { $0.id == id }) else {
            store.toast = .init(text: "这条已经不在对话里了。")
            return
        }
        if i < start { first = store.items[max(0, i - 10)].id }
        follow.pinned = false
        // 等那一页收下去
        try? await Task.sleep(for: .milliseconds(420))
        let row = ChatRow.build(store, shell, from: start).first { $0.holds(id) }
        withAnimation(Motion.send) { proxy.scrollTo(row?.id ?? id, anchor: .center) }
        try? await Task.sleep(for: .milliseconds(250))
        withAnimation(Motion.calm) { shell.highlight = id }
        try? await Task.sleep(for: .seconds(1.1))
        withAnimation(.easeOut(duration: 0.5)) { shell.highlight = nil }
    }

    // MARK: 滚到底部

    private var jump: some View {
        GlassEffectContainer {
            if showsJump, shell.tab == nil {
                Button {
                    follow.pinned = true
                    follow.dragging = false
                    follow.scroll?.stopScrollingAndZooming()
                    stick(Motion.send)
                    withAnimation(Motion.morph) { showsJump = false }
                } label: {
                    Image(systemName: "chevron.down")
                        .font(.system(size: 12, weight: .bold))
                        .foregroundStyle(Palette.userText)
                        .offset(y: 0.5)
                        .frame(width: 32, height: 32)
                        .floating(Circle(), solid: Palette.accentFill, tint: Palette.accentFill)
                        .overlay { Circle().strokeBorder(Palette.accentEdge, lineWidth: 1) }
                        .hit(6)
                }
                .buttonStyle(.plain)
                .glassEffectTransition(.materialize)
                .transition(.opacity)
                .accessibilityLabel("回到最新")
                .accessibilityIdentifier("chat.toBottom")
            }
        }
        .padding(.bottom, 18)
    }
}

/// 找到系统的滚动视图，内容高度一变就告诉 Follow
private struct Keeper: UIViewRepresentable {
    let follow: Follow

    func makeUIView(context: Context) -> Probe {
        let v = Probe()
        v.follow = follow
        v.isUserInteractionEnabled = false
        v.isAccessibilityElement = false
        return v
    }
    func updateUIView(_ v: Probe, context: Context) {}

    final class Probe: UIView {
        var follow: Follow?
        private var watch: NSKeyValueObservation?

        override func didMoveToWindow() {
            super.didMoveToWindow()
            watch = nil
            guard window != nil else { return }
            var v = superview
            while let now = v, !(now is UIScrollView) { v = now.superview }
            follow?.scroll = v as? UIScrollView
            watch = follow?.scroll?.observe(\.contentSize, options: [.old, .new]) { [weak self] _, change in
                MainActor.assumeIsolated {
                    guard let old = change.oldValue, let new = change.newValue else { return }
                    self?.follow?.resized(from: old.height, to: new.height)
                }
            }
        }
    }
}

extension ChatRow {
    func holds(_ item: Item.ID) -> Bool {
        switch face {
        case let .mine(i), let .text(i), let .card(i, _): i.id == item
        default: false
        }
    }
}

/// 还没有对话：说清这里能做什么，给几句能直接点的
private struct EmptyChat: View {
    @Environment(AgentStore.self) private var store
    let send: @MainActor (String) -> Void
    private let starters = ["你能帮我做什么？", "看看我明天有什么安排", "今晚 8 点提醒我给妈妈打电话"]

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("我是\(store.displayName)。要做什么，直接跟我说。")
                .bodyText()
                .foregroundStyle(Palette.text)
                .padding(.bottom, 6)
            ForEach(starters, id: \.self) { s in
                Button { send(s) } label: {
                    Text(s)
                        .font(.subheadline)
                        .foregroundStyle(Palette.text)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 8)
                        .frame(maxWidth: .infinity, minHeight: 38, alignment: .leading)
                        .overlay {
                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                .strokeBorder(Palette.dashed, style: StrokeStyle(lineWidth: 1, dash: [2, 2]))
                        }
                        .hit(4)
                }
                .buttonStyle(.plain)
            }
        }
        .padding(16)
        .background(Palette.bubble, in: RoundedRectangle(cornerRadius: Metric.radius, style: .continuous))
        .padding(.top, 8)
    }
}
