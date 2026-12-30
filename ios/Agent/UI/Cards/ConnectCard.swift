import SwiftUI

struct ConnectCardView: View {
    @Environment(AgentStore.self) private var store
    @Environment(Shell.self) private var shell
    @Environment(\.column) private var column
    @Environment(\.accessibilityReduceMotion) private var calm
    @Environment(\.dynamicTypeSize) private var type
    let item: Item
    let card: ConnectCard
    /// 截图里卡片宽 240，里面 208。字放大时跟着变宽
    @ScaledMetric(relativeTo: .body) private var inner: CGFloat = 208

    private var connector: Connector? { store.connector(card.connectorId) }
    private var name: String { connector?.name ?? "这个服务" }

    private var status: ConnectCard.Status {
        if card.status == .on { return .on }
        if shell.connecting.contains(card.connectorId) { return .connecting }
        // 服务已经连上，不管是不是从这张卡片连的
        if connector?.status == .on, !lacks { return .on }
        // 别的设备连到一半，或者上次没走完：不能锁在这里，照样能点
        return card.status == .connecting ? .idle : card.status
    }

    /// 连着，但没给这张卡片要的那种权限
    private var lacks: Bool {
        guard let c = connector, c.status == .on, let need = card.need else { return false }
        return !c.granted.contains(need) && c.scopes.contains { $0.id == need }
    }

    private var title: String {
        switch status {
        case .idle where lacks: "加权限"
        case .idle, .declined: "连接"
        case .connecting: "正在连接"
        case .on: "已连接"
        case .expired: "重新连接"
        case .failed: "再试一次"
        }
    }

    /// 连上了或者正在连，按钮就不能点
    private var locked: Bool { status == .on || status == .connecting }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            header
            if status == .failed { ProblemLine(text: card.error ?? "没有连上。") }
            button
            if status == .idle || status == .failed || status == .expired { choices.transition(.opacity) }
        }
        .frame(width: min(inner, column * Metric.agentWidth - 32), alignment: .leading)
        .animation(Motion.morph, value: status)
        .sensoryFeedback(trigger: status) { _, now in feedback(now) }
        .onChange(of: status) { _, now in
            if now == .on { announce("\(name) 已连接") }
            if now == .failed { announce(card.error ?? "没有连上") }
        }
    }

    private func feedback(_ now: ConnectCard.Status) -> SensoryFeedback? {
        switch now {
        case .on: .success
        case .failed: .error
        default: nil
        }
    }

    private var header: some View {
        HStack(spacing: 12) {
            ConnectorIcon(icon: connector?.icon ?? "symbol:plug", size: 44)
                .modifier(Pop(trigger: status == .on))
            VStack(alignment: .leading, spacing: 3) {
                Text(name).font(.body.weight(.medium)).foregroundStyle(Palette.text)
                Text(status == .expired ? "登录过期了" : lacks ? "还没允许它改动" : "连接器").font(.footnote).foregroundStyle(Palette.textSecondary)
            }
            .fixedSize(horizontal: false, vertical: true)
        }
        .accessibilityElement(children: .combine)
    }

    private var button: some View {
        Button { shell.open(.auth(card.connectorId, need: card.need)) } label: {
            ZStack {
                HStack(spacing: 6) {
                    if status == .connecting {
                        ProgressView().controlSize(.small).tint(Palette.text)
                    } else if status == .on {
                        Image(systemName: "checkmark").font(.footnote.weight(.semibold))
                    }
                    Text(title)
                }
                .id(status)
                .transition(calm ? AnyTransition.opacity : AnyTransition.push(from: .bottom))
            }
            .frame(maxWidth: .infinity)
            .clipped()
        }
        .buttonStyle(PillStyle())
        .allowsHitTesting(!locked)
        .accessibilityLabel(locked ? "\(name)\(title)" : "\(title) \(name)")
        .accessibilityRemoveTraits(locked ? .isButton : [])
        .accessibilityIdentifier("card.connect.button")
    }

    private var choices: some View {
        VStack(spacing: 0) {
            ForEach(others) { c in
                Button("改用 \(c.name)") { shell.open(.auth(c.id, need: card.need)) }
                    .buttonStyle(Choice(color: Palette.text))
                    .accessibilityIdentifier("card.connect.other.\(c.id)")
            }
            Button("先不连") { store.act(item.id, .declined) }
                .buttonStyle(Choice())
                .accessibilityIdentifier("card.connect.skip")
        }
        // 每行 44 高、互不重叠；上下各收 12，只有一行时不会把卡片撑高。字很大时已经占满 44，就不收了
        .padding(.vertical, type.isAccessibilitySize ? 0 : -12)
    }

    /// 上下挨着的几行小字按钮，各占各的地方。范围叠在一起的话，点「改用」会点成「先不连」
    private struct Choice: ButtonStyle {
        var color = Palette.textSecondary
        func makeBody(configuration: Configuration) -> some View {
            configuration.label
                .font(.footnote)
                .foregroundStyle(color)
                .multilineTextAlignment(.center)
                .opacity(configuration.isPressed ? 0.5 : 1)
                .frame(maxWidth: .infinity, minHeight: 44)
                .contentShape(.rect)
        }
    }

    private var others: [Connector] { (card.alternatives ?? []).compactMap { store.connector($0) } }
}

/// 连上的那一下，图标轻轻弹一下
private struct Pop: ViewModifier {
    @Environment(\.accessibilityReduceMotion) private var calm
    let trigger: Bool
    func body(content: Content) -> some View {
        content.keyframeAnimator(initialValue: 1.0, trigger: trigger) { [calm] view, scale in
            view.scaleEffect(calm ? 1 : scale)
        } keyframes: { _ in
            SpringKeyframe(trigger ? 1.14 : 1, duration: 0.16)
            SpringKeyframe(1, duration: 0.34, spring: .bouncy)
        }
    }
}
