import SwiftUI

// MARK: - 进度

struct ProgressCardView: View {
    let card: ProgressCard
    @State private var opened = false

    private var folded: Bool { (card.done || card.stopped == true) && !opened }
    private var summary: String {
        let n = card.steps.filter { $0.state == .done }.count
        if card.stopped == true { return n == 0 ? "停下了" : "停下了，做了 \(n) 步" }
        return card.steps.contains { $0.state == .failed } ? "做了 \(n) 步，有一步没成" : "做了 \(n) 步"
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            if card.done || card.stopped == true {
                Button { withAnimation(Motion.morph) { opened.toggle() } } label: {
                    HStack(spacing: 8) {
                        Image(systemName: card.stopped == true ? "stop.circle" : "checkmark.circle").accessibilityHidden(true)
                        Text(summary)
                        Image(systemName: "chevron.down")
                            .font(.caption.weight(.semibold))
                            .rotationEffect(.degrees(opened ? 180 : 0))
                            .accessibilityHidden(true)
                    }
                    .font(.subheadline)
                    .foregroundStyle(Palette.textSecondary)
                    .hit(12)
                }
                .buttonStyle(.plain)
                .accessibilityHint(opened ? "收起来" : "看每一步")
                .transition(.opacity)
            }
            if !folded {
                ForEach(card.steps) { step in
                    StepLine(step: step, stopped: card.stopped == true).transition(.opacity)
                }
            }
        }
        .padding(.vertical, folded ? -2 : 0)
        .animation(Motion.morph, value: card)
    }
}

private struct StepLine: View {
    @Environment(AgentStore.self) private var store
    let step: ProgressCard.Step
    let stopped: Bool

    private var word: String {
        switch step.state {
        case .doing: stopped ? "停下了" : "正在做"
        case .done: "做完了"
        case .failed: "没成"
        }
    }

    var body: some View {
        HStack(spacing: 10) {
            ZStack {
                switch step.state {
                case .doing where !stopped: ProgressView().controlSize(.small)
                case .doing: Image(systemName: "minus.circle").foregroundStyle(Palette.textSecondary)
                case .done: Image(systemName: "checkmark").font(.footnote.weight(.bold)).foregroundStyle(Palette.success)
                case .failed: Image(systemName: "xmark").font(.footnote.weight(.bold)).foregroundStyle(Palette.danger)
                }
            }
            .frame(width: 20, height: 20)
            if let c = store.connector(step.connectorId) { ConnectorIcon(icon: c.icon, size: 20) }
            Text(step.label)
                .font(.subheadline)
                .foregroundStyle(step.state == .doing ? Palette.text : Palette.textSecondary)
                .fixedSize(horizontal: false, vertical: true)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(step.label)，\(word)")
    }
}

// MARK: - 日程

struct AgendaCardView: View {
    let card: AgendaCard
    @ScaledMetric(relativeTo: .subheadline) private var timeWidth: CGFloat = 44

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            CardTitle(text: card.title)
            if card.items.isEmpty {
                Text("没有安排，这天是空的。").font(.subheadline).foregroundStyle(Palette.textSecondary)
            }
            VStack(alignment: .leading, spacing: 0) {
                ForEach(Array(card.items.enumerated()), id: \.element.id) { i, e in
                    if i > 0, e.clash == true { clash }
                    line(e, last: i == card.items.count - 1)
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func line(_ e: AgendaCard.Entry, last: Bool) -> some View {
        HStack(alignment: .top, spacing: 12) {
            VStack(alignment: .trailing, spacing: 2) {
                if e.allDay == true {
                    Text("全天").foregroundStyle(Palette.text)
                } else {
                    Text(Fmt.clock(Date(ms: e.start))).foregroundStyle(Palette.text)
                    Text(Fmt.clock(Date(ms: e.end))).font(.footnote).foregroundStyle(Palette.textSecondary)
                }
            }
            .font(.subheadline.weight(.medium))
            .monospacedDigit()
            .frame(minWidth: timeWidth, alignment: .trailing)
            .fixedSize()

            rail(dot: e.clash == true ? Palette.warning : Palette.textSecondary, tail: !last)

            VStack(alignment: .leading, spacing: 2) {
                Text(e.title).font(.subheadline.weight(.medium)).foregroundStyle(Palette.text)
                if let n = e.note, !n.isEmpty { Text(n).font(.footnote).foregroundStyle(Palette.textSecondary) }
            }
            .fixedSize(horizontal: false, vertical: true)
            .padding(.bottom, last ? 0 : 16)
        }
        .fixedSize(horizontal: false, vertical: true)
        .accessibilityElement(children: .combine)
    }

    private func rail(dot: Color, tail: Bool) -> some View {
        VStack(spacing: 3) {
            Circle().fill(dot).frame(width: 7, height: 7).padding(.top, 6)
            Rectangle().fill(tail ? Palette.dashed : .clear).frame(width: 1).frame(maxHeight: .infinity)
        }
        .frame(width: 7)
        .accessibilityHidden(true)
    }

    private var clash: some View {
        HStack(spacing: 12) {
            Color.clear.frame(width: timeWidth, height: 1)
            Label("撞上了", systemImage: "exclamationmark.triangle.fill")
                .font(.footnote.weight(.medium))
                .foregroundStyle(Palette.warning)
        }
        .padding(.top, -6)
        .padding(.bottom, 10)
    }
}

// MARK: - 选项

struct ChoicesCardView: View {
    @Environment(AgentStore.self) private var store
    @Environment(\.dynamicTypeSize) private var type
    let item: Item
    let card: ChoicesCard
    /// 点下去马上收起来，不等服务器
    @State private var mine: String?

    private var picked: String? { card.picked ?? mine }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            CardTitle(text: card.title)
            ForEach(card.options.filter { picked == nil || picked == $0.id }) { o in
                Button {
                    withAnimation(Motion.morph) { mine = o.id }
                    // 没送到就放开，让你能重选
                    store.act(item.id, .pick(o.id)) { mine = nil }
                } label: { option(o) }
                .buttonStyle(ChoiceStyle())
                .allowsHitTesting(picked == nil)
                .accessibilityAddTraits(picked == o.id ? .isSelected : [])
                .accessibilityIdentifier("card.choices.\(o.id)")
                .transition(.opacity)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .animation(Motion.morph, value: picked)
        .sensoryFeedback(.selection, trigger: mine)
    }

    private func option(_ o: ChoicesCard.Option) -> some View {
        // 字很大时小标签放到名字下面，不和名字抢地方
        let line = type.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4)) : AnyLayout(HStackLayout(spacing: 8))
        return HStack(spacing: 10) {
            VStack(alignment: .leading, spacing: 3) {
                line {
                    Text(o.title).font(.body.weight(.medium)).foregroundStyle(Palette.text).multilineTextAlignment(.leading)
                    if let tag = o.tag, !tag.isEmpty {
                        Text(tag)
                            .font(.footnote)
                            .foregroundStyle(Palette.accentText)
                            .padding(.horizontal, 7)
                            .padding(.vertical, 2)
                            .overlay { Capsule().strokeBorder(Palette.accentEdge, lineWidth: 1) }
                            .fixedSize()
                    }
                }
                if !o.meta.isEmpty {
                    Text(o.meta.joined(separator: " · ")).font(.subheadline).foregroundStyle(Palette.textSecondary).multilineTextAlignment(.leading)
                }
            }
            .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            if picked == o.id {
                Image(systemName: "checkmark").font(.body.weight(.semibold)).foregroundStyle(Palette.accentText).transition(.scale.combined(with: .opacity))
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 10)
        .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
        .contentShape(.rect)
    }

    private struct ChoiceStyle: ButtonStyle {
        func makeBody(configuration: Configuration) -> some View {
            configuration.label
                .background(Palette.bubbleControl, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                .brightness(configuration.isPressed ? 0.06 : 0)
                .scaleEffect(configuration.isPressed ? 0.985 : 1)
                .animation(Motion.tap, value: configuration.isPressed)
        }
    }
}

// MARK: - 购物清单

struct BasketCardView: View {
    @Environment(AgentStore.self) private var store
    @Environment(\.dynamicTypeSize) private var type
    let item: Item
    let card: BasketCard

    private var empty: Bool { card.items.allSatisfy { $0.qty == 0 } }
    private var count: Int { card.items.reduce(0) { $0 + $1.qty } }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            CardTitle(text: card.title)
            ForEach(card.items.filter { card.isEditing || $0.qty > 0 }) { line in
                row(line).transition(.opacity)
            }
            Hairline()
            if card.fee > 0 { sum("配送费", card.fee, strong: false) }
            sum("一共", card.total, strong: true)
            if card.isEditing {
                Button(card.confirm) { store.act(item.id, .confirm) }
                    .buttonStyle(PillStyle(kind: .strong))
                    .disabled(empty || store.acting.contains(item.id))
                    .accessibilityIdentifier("card.basket.confirm")
            } else {
                DoneLine(text: "确认了，\(count) 件").transition(.opacity)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .animation(Motion.morph, value: card.status)
        .sensoryFeedback(.selection, trigger: count)
        .sensoryFeedback(.success, trigger: card.status)
    }

    private func row(_ l: BasketCard.Line) -> some View {
        let layout = type.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 6)) : AnyLayout(HStackLayout(spacing: 8))
        return layout {
            VStack(alignment: .leading, spacing: 2) {
                Text(l.name).font(.body).foregroundStyle(Palette.text)
                Text([Fmt.money(l.price, card.currency), l.note].compactMap { $0 }.joined(separator: " · "))
                    .font(.footnote)
                    .foregroundStyle(Palette.textSecondary)
            }
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity, alignment: .leading)
            .opacity(l.qty == 0 ? 0.5 : 1)
            if card.isEditing {
                HStack(spacing: 0) {
                    step("minus", "少一件\(l.name)", "card.basket.minus.\(l.id)", l, -1).disabled(l.qty == 0)
                    Text("\(l.qty)")
                        .font(.body.weight(.medium))
                        .monospacedDigit()
                        .contentTransition(.numericText(value: Double(l.qty)))
                        .frame(minWidth: 26)
                        .foregroundStyle(l.qty == 0 ? Palette.textSecondary : Palette.text)
                        .accessibilityLabel("\(l.qty) 件")
                    step("plus", "多一件\(l.name)", "card.basket.plus.\(l.id)", l, 1).disabled(l.qty >= 99)
                }
                .padding(.trailing, -7)
            } else {
                Text("× \(l.qty)").font(.subheadline).monospacedDigit().foregroundStyle(Palette.textSecondary)
            }
        }
    }

    private func step(_ symbol: String, _ label: String, _ id: String, _ l: BasketCard.Line, _ by: Int) -> some View {
        Button {
            // 连着点时界面可能还没来得及重画，按现在的数量算，不按画出来的那个
            var now = l.qty
            if case let .basket(b)? = store.item(item.id)?.card { now = b.items.first { $0.id == l.id }?.qty ?? now }
            store.act(item.id, .qty(id: l.id, now + by))
        } label: { Image(systemName: symbol) }
            .buttonStyle(StepStyle())
            .accessibilityLabel(label)
            .accessibilityIdentifier(id)
    }

    /// 系统的按钮放在能滚动的地方，连着快点时每一串会少算一下（在模拟器里量过，单独的点击手势不会）。
    /// 所以自己接点击：点一下就缩一下，点几下算几下
    private struct StepStyle: PrimitiveButtonStyle {
        func makeBody(configuration: Configuration) -> some View { Face(button: configuration) }

        private struct Face: View {
            let button: PrimitiveButtonStyleConfiguration
            @Environment(\.isEnabled) private var enabled
            @Environment(\.accessibilityReduceMotion) private var calm
            @State private var taps = 0

            var body: some View {
                button.label
                    .font(.footnote.weight(.semibold))
                    // 圆的大小固定，符号别长到外面
                    .dynamicTypeSize(...DynamicTypeSize.xxLarge)
                    .foregroundStyle(Palette.text)
                    .frame(width: 30, height: 30)
                    .background(Palette.bubbleControl, in: .circle)
                    .keyframeAnimator(initialValue: 1.0, trigger: taps) { [calm] view, scale in
                        view.scaleEffect(calm ? 1 : scale)
                    } keyframes: { _ in
                        CubicKeyframe(0.86, duration: 0.07)
                        SpringKeyframe(1, duration: 0.26, spring: .snappy)
                    }
                    .opacity(enabled ? 1 : 0.4)
                    .frame(width: 44, height: 44)
                    .contentShape(.rect)
                    .onTapGesture {
                        taps += 1
                        button.trigger()
                    }
                    .accessibilityAddTraits(.isButton)
                    .accessibilityAction { button.trigger() }
            }
        }
    }

    private func sum(_ label: String, _ v: Double, strong: Bool) -> some View {
        HStack {
            Text(label).foregroundStyle(strong ? Palette.text : Palette.textSecondary)
            Spacer()
            Text(Fmt.money(v, card.currency))
                .monospacedDigit()
                .contentTransition(.numericText(value: v))
                .foregroundStyle(strong ? Palette.text : Palette.textSecondary)
        }
        .font(strong ? .headline : .subheadline)
        .accessibilityElement(children: .combine)
    }
}
