import SwiftUI

struct ApprovalCardView: View {
    @Environment(AgentStore.self) private var store
    let item: Item
    let card: ApprovalCard
    @State private var text = ""
    @State private var always = false
    @State private var edited = false

    private var busy: Bool { store.acting.contains(item.id) }
    private var icon: String? { store.connector(card.connectorId)?.icon }

    var body: some View {
        ZStack(alignment: .topLeading) { face }
            .animation(Motion.morph, value: card.status)
            .onChange(of: card.body, initial: true) { _, new in
                if !edited { text = new ?? "" }
            }
            .sensoryFeedback(trigger: card.status) { _, now in feedback(now) }
            .onChange(of: card.status) { _, now in
                if now == .done { announce(card.done) }
                if now == .failed { announce(card.error ?? "没有成功") }
            }
    }

    private func feedback(_ now: ApprovalCard.Status) -> SensoryFeedback? {
        switch now {
        case .done: .success
        case .failed: .error
        default: nil
        }
    }

    /// 旧的先走，新的再来，两层字不叠在一起
    private static let swap = AnyTransition.asymmetric(
        insertion: .opacity.animation(.easeOut(duration: 0.2).delay(0.12)), removal: .opacity.animation(.easeOut(duration: 0.12)))

    @ViewBuilder private var face: some View {
        switch card.status {
        case .done:
            DoneLine(text: card.done, note: card.auto == true ? "按你的设置自动完成" : nil).transition(Self.swap)
        case .denied:
            DoneLine(text: "没有执行：\(card.title)", symbol: "minus.circle.fill", color: Palette.textSecondary).transition(Self.swap)
        default:
            form.transition(Self.swap)
        }
    }

    private var form: some View {
        VStack(alignment: .leading, spacing: 14) {
            CardTitle(text: card.title, icon: icon)

            if !card.rows.isEmpty {
                VStack(alignment: .leading, spacing: 8) {
                    ForEach(card.rows, id: \.self) { RowLine(row: $0) }
                }
            }

            if card.body != nil { message }

            if card.danger == true {
                Label("做了就不能撤回。", systemImage: "exclamationmark.triangle.fill").font(.subheadline).foregroundStyle(Palette.warning)
            }
            if card.status == .failed { ProblemLine(text: card.error ?? "没有成功。") }

            if card.status == .sending {
                Undo(until: card.undoUntil, label: card.confirm) { store.act(item.id, .undo) }.disabled(busy).transition(.opacity)
            } else if card.isOpen {
                if let label = card.always { alwaysRow(label) }
                buttons.transition(.opacity)
            }
        }
    }

    private var editable: Bool { card.editable == true && card.isOpen }

    @ViewBuilder private var message: some View {
        if editable {
            TextField("正文", text: $text, axis: .vertical)
                .font(.body)
                .lineHeight(.multiple(factor: 1.32))
                .foregroundStyle(Palette.text)
                .tint(Palette.cursor)
                .lineLimit(1...14)
                .padding(12)
                .background(Palette.bubbleControl, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                .onChange(of: text) { _, new in edited = new != card.body }
                .accessibilityLabel("正文，可以直接改")
        } else {
            // 发出去的是哪一份，服务器说了算：也可能是在电脑上改了发的
            Text(card.body ?? "")
                .font(.body)
                .lineHeight(.multiple(factor: 1.32))
                .foregroundStyle(Palette.text)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    private func alwaysRow(_ label: String) -> some View {
        Button { always.toggle() } label: {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Image(systemName: always ? "checkmark.square.fill" : "square")
                    .foregroundStyle(always ? Palette.accentText : Palette.textSecondary)
                    .contentTransition(.symbolEffect(.replace))
                Text(label).font(.subheadline).foregroundStyle(Palette.text).multilineTextAlignment(.leading)
                Spacer(minLength: 0)
            }
            .hit(12)
        }
        .buttonStyle(.plain)
        .sensoryFeedback(.selection, trigger: always)
        .accessibilityAddTraits(always ? .isSelected : [])
        .accessibilityIdentifier("card.approval.always")
    }

    private var buttons: some View {
        HStack(spacing: 8) {
            Button(card.deny) { store.act(item.id, .deny) }
                .buttonStyle(PillStyle())
                .accessibilityIdentifier("card.approval.deny")
            Button(card.status == .failed ? "再试一次" : card.confirm) {
                store.act(item.id, .approve(body: card.editable == true ? text : nil, always: always))
            }
            .buttonStyle(PillStyle(kind: .strong))
            .accessibilityIdentifier("card.approval.confirm")
        }
        .disabled(busy)
    }
}

/// 「标签 值」，改动前的值划掉
private struct RowLine: View {
    @Environment(\.dynamicTypeSize) private var type
    let row: CardRow

    var body: some View {
        let layout = type.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 2)) : AnyLayout(HStackLayout(alignment: .firstTextBaseline, spacing: 12))
        layout {
            Text(row.label).foregroundStyle(Palette.textSecondary).frame(minWidth: 34, alignment: .leading)
            value.foregroundStyle(Palette.text).fixedSize(horizontal: false, vertical: true)
        }
        .font(.subheadline)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(row.was.map { "\(row.label)，从 \($0) 改成 \(row.value)" } ?? "\(row.label)，\(row.value)")
    }

    private var value: Text {
        guard let was = row.was else { return Text(row.value) }
        let old: Text = Text(was).strikethrough().foregroundStyle(Palette.textSecondary)
        let arrow: Text = Text(Image(systemName: "arrow.right")).foregroundStyle(Palette.textSecondary)
        let new: Text = Text(row.value).fontWeight(.medium)
        return Text("\(old)  \(arrow)  \(new)")
    }
}

/// 发送中的倒计时环和「撤销」。到点以后等服务器说发好了
private struct Undo: View {
    let until: Millis?
    let label: String
    let action: () -> Void
    @State private var began = Date.now

    /// 手机和服务器的钟可能差几秒，差得离谱时按 5 秒算
    private var total: Double {
        guard let until else { return 0 }
        let left = Date(ms: until).timeIntervalSince(began)
        return (1...30).contains(left) ? left : 5
    }

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 30, paused: total == 0)) { t in
            let left = max(0, total - t.date.timeIntervalSince(began))
            HStack(spacing: 10) {
                if left > 0 {
                    ZStack {
                        Circle().stroke(Palette.dashed, lineWidth: 2.5)
                        Circle().trim(from: 0, to: left / total)
                            .stroke(Palette.accentText, style: StrokeStyle(lineWidth: 2.5, lineCap: .round))
                            .rotationEffect(.degrees(-90))
                        // 圆环大小固定，数字别长到环外面；旁边那句话照样跟着变大
                        Text("\(Int(left.rounded(.up)))").font(.caption2.weight(.semibold)).monospacedDigit().foregroundStyle(Palette.text)
                            .dynamicTypeSize(...DynamicTypeSize.xxLarge)
                    }
                    .frame(width: 24, height: 24)
                    .accessibilityHidden(true)
                    Text("马上就\(label)").font(.subheadline).foregroundStyle(Palette.textSecondary)
                    Spacer(minLength: 8)
                    Button("撤销", action: action)
                        .buttonStyle(PillStyle(wide: false))
                        .accessibilityIdentifier("card.approval.undo")
                } else {
                    ProgressView().controlSize(.small)
                    Text("正在处理").font(.subheadline).foregroundStyle(Palette.textSecondary)
                }
            }
            .frame(minHeight: 36)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}
