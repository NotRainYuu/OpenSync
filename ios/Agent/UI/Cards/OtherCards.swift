import SwiftUI

// MARK: - 去对方 App

struct HandoffCardView: View {
    @Environment(AgentStore.self) private var store
    let item: Item
    let card: HandoffCard

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .top, spacing: 12) {
                ConnectorIcon(icon: store.connector(card.connectorId)?.icon ?? "symbol:globe", size: 44)
                VStack(alignment: .leading, spacing: 3) {
                    Text(card.title).font(.body.weight(.medium)).foregroundStyle(Palette.text)
                    Text(card.note).font(.subheadline).foregroundStyle(Palette.textSecondary)
                }
                .fixedSize(horizontal: false, vertical: true)
            }
            .accessibilityElement(children: .combine)
            Button(action: open) {
                HStack(spacing: 6) {
                    Text(card.button)
                    Image(systemName: "arrow.up.right").font(.footnote.weight(.semibold)).accessibilityHidden(true)
                }
            }
            .buttonStyle(PillStyle(kind: card.opened == true ? .quiet : .strong))
            .accessibilityIdentifier("card.handoff.open")
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .animation(Motion.morph, value: card.opened)
    }

    /// 先试对方的 App，没装就开网页
    private func open() {
        Task {
            var opened = false
            for s in [card.url, card.fallbackUrl].compactMap({ $0 }) {
                guard let url = URL(string: s) else { continue }
                opened = await UIApplication.shared.open(url)
                if opened { break }
            }
            if opened {
                store.act(item.id, .opened)
            } else {
                store.toast = .init(text: "打不开，这台手机上可能没装。", isError: true)
            }
        }
    }
}

// MARK: - 提醒

struct ReminderCardView: View {
    @Environment(AgentStore.self) private var store
    @Environment(Shell.self) private var shell
    let id: String

    var body: some View {
        if let r = store.reminder(id) {
            HStack(spacing: 12) {
                Image(systemName: r.isDone ? "checkmark" : r.isPaused ? "bell.slash.fill" : "bell.fill")
                    .font(.system(size: 18))
                    .foregroundStyle(r.isDone || r.isPaused ? Palette.textSecondary : Palette.text)
                    .contentTransition(.symbolEffect(.replace))
                    .frame(width: 44, height: 44)
                    .background(Palette.bubbleControl, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 3) {
                    Text(r.text).font(.body.weight(.medium)).foregroundStyle(r.isDone ? Palette.textSecondary : Palette.text)
                    Text(note(r)).font(.subheadline).foregroundStyle(Palette.textSecondary)
                }
                .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 4)
                if !r.isDone {
                    Button("改") { shell.open(.reminder(id)) }
                        .buttonStyle(PillStyle(wide: false))
                        .accessibilityLabel("改这条提醒")
                }
            }
            .accessibilityElement(children: .contain)
        } else {
            DoneLine(text: "这条提醒删掉了", symbol: "bell.slash.fill", color: Palette.textSecondary)
        }
    }

    private func note(_ r: Reminder) -> String {
        r.isDone ? "已完成" : r.isPaused ? "暂停了 · \(Fmt.when(r))" : Fmt.when(r)
    }
}

// MARK: - 来源

struct SourcesCardView: View {
    @Environment(\.openURL) private var openURL
    let card: SourcesCard

    var body: some View {
        Flow(spacing: 8) {
            ForEach(card.items, id: \.self) { s in
                Button {
                    if let u = URL(string: s.url) { openURL(u) }
                } label: {
                    HStack(spacing: 5) {
                        Image(systemName: "globe").font(.footnote).foregroundStyle(Palette.textSecondary)
                        Text(s.site).font(.footnote)
                    }
                }
                .buttonStyle(PillStyle(wide: false, height: 32))
                .accessibilityLabel("来源：\(s.title)，\(s.site)")
                .accessibilityAddTraits(.isLink)
            }
        }
        .padding(-4)
    }
}

// MARK: - 打电话

struct CallCardView: View {
    @Environment(AgentStore.self) private var store
    let item: Item
    let card: CallCard
    @State private var opened = false

    private var busy: Bool { store.acting.contains(item.id) }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            header
            switch card.status {
            case .waiting: waiting.transition(.opacity)
            case .dialing, .live: active.transition(.opacity)
            case .ended, .failed: ended.transition(.opacity)
            case .denied:
                DoneLine(text: "没有打", symbol: "minus.circle.fill", color: Palette.textSecondary).transition(.opacity)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .animation(Motion.morph, value: card.status)
        .animation(Motion.arrive, value: card.lines.count)
        .sensoryFeedback(trigger: card.status) { _, now in
            switch now {
            case .live: .impact(weight: .medium)
            case .ended: .success
            case .failed: .error
            default: nil
            }
        }
        .onChange(of: card.status) { _, now in
            switch now {
            case .dialing: announce("正在拨给\(card.name)")
            case .live: announce("接通了")
            case .ended: announce(card.result ?? "通话结束")
            default: break
            }
        }
    }

    private var header: some View {
        HStack(spacing: 12) {
            CallMark(status: card.status)
            VStack(alignment: .leading, spacing: 3) {
                Text(card.name).font(.body.weight(.medium)).foregroundStyle(Palette.text)
                Group {
                    switch card.status {
                    case .dialing: Text("正在拨号")
                    case .live:
                        Text(Date(ms: card.startedAt ?? Date.now.ms), style: .timer).monospacedDigit()
                    default: Text(card.number)
                    }
                }
                .font(.subheadline)
                .foregroundStyle(Palette.textSecondary)
                if card.simulated == true {
                    Text("模拟通话").font(.footnote).foregroundStyle(Palette.textSecondary)
                }
            }
            .fixedSize(horizontal: false, vertical: true)
        }
        .accessibilityElement(children: .combine)
    }

    private var waiting: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text(card.purpose).bodyText().foregroundStyle(Palette.text).fixedSize(horizontal: false, vertical: true)
            if !card.shares.isEmpty {
                VStack(alignment: .leading, spacing: 10) {
                    Text("会告诉对方").font(.footnote).foregroundStyle(Palette.textSecondary)
                    ForEach(card.shares) { s in
                        Switch(isOn: Binding(get: { s.on }, set: { store.act(item.id, .share(id: s.id, on: $0)) })) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(s.label).font(.subheadline).foregroundStyle(Palette.text)
                                Text(s.value).font(.footnote).foregroundStyle(Palette.textSecondary)
                            }
                            .fixedSize(horizontal: false, vertical: true)
                        }
                    }
                }
            }
            HStack(spacing: 8) {
                Button("不打") { store.act(item.id, .deny) }
                    .buttonStyle(PillStyle())
                    .accessibilityIdentifier("card.call.deny")
                Button("拨打") { store.act(item.id, .call) }
                    .buttonStyle(PillStyle(kind: .strong))
                    .accessibilityIdentifier("card.call.dial")
            }
            .disabled(busy)
        }
    }

    private var active: some View {
        VStack(alignment: .leading, spacing: 14) {
            if !card.lines.isEmpty { Transcript(lines: Array(card.lines.enumerated().suffix(3)), name: card.name).clipped() }
            Button { store.act(item.id, .hangup) } label: {
                Label("挂断", systemImage: "phone.down.fill")
            }
            .buttonStyle(PillStyle(kind: .danger))
            .disabled(busy)
            .accessibilityIdentifier("card.call.hangup")
        }
    }

    private var ended: some View {
        VStack(alignment: .leading, spacing: 12) {
            if card.status == .failed {
                ProblemLine(text: card.result ?? "没有打通。")
            } else {
                DoneLine(text: card.result ?? (card.cut == true ? "你挂断了" : "通话结束"), note: length)
            }
            if !card.lines.isEmpty {
                Button { withAnimation(Motion.morph) { opened.toggle() } } label: {
                    HStack(spacing: 6) {
                        Text(opened ? "收起" : "看通话内容")
                        Image(systemName: "chevron.down").font(.caption.weight(.semibold)).rotationEffect(.degrees(opened ? 180 : 0))
                    }
                }
                .buttonStyle(PillStyle())
                if opened { Transcript(lines: Array(card.lines.enumerated()), name: card.name).transition(.opacity) }
            }
        }
    }

    private var length: String? {
        guard let a = card.startedAt, let b = card.endedAt else { return card.cut == true ? "你挂断了" : nil }
        return (card.cut == true ? "你挂断了 · " : "") + "通话 " + Fmt.length(from: a, to: b)
    }
}

private struct Transcript: View {
    @Environment(AgentStore.self) private var store
    @Environment(\.accessibilityReduceMotion) private var calm
    let lines: [EnumeratedSequence<[CallCard.Line]>.Element]
    let name: String

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            ForEach(lines, id: \.offset) { _, line in
                VStack(alignment: .leading, spacing: 2) {
                    Text(line.who == "ai" ? store.displayName : name).font(.footnote).foregroundStyle(Palette.textSecondary)
                    Text(line.text).font(.subheadline).foregroundStyle(Palette.text)
                }
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
                .accessibilityElement(children: .combine)
                // 新的一句从下面推上来
                .transition(calm ? AnyTransition.opacity : AnyTransition.asymmetric(insertion: .move(edge: .bottom).combined(with: .opacity), removal: .opacity))
            }
        }
    }
}

/// 拨号时圆环向外扩散，接通后变成波形
private struct CallMark: View {
    @Environment(\.accessibilityReduceMotion) private var calm
    let status: CallCard.Status

    var body: some View {
        ZStack {
            if status == .dialing, !calm {
                TimelineView(.animation(minimumInterval: 1.0 / 30)) { t in
                    let s = t.date.timeIntervalSinceReferenceDate
                    ZStack {
                        ForEach(0..<3, id: \.self) { i in
                            let p = (s / 2.1 + Double(i) / 3).truncatingRemainder(dividingBy: 1)
                            Circle()
                                .stroke(Palette.accentText, lineWidth: 1.5)
                                .scaleEffect(1 + 0.55 * p)
                                .opacity((1 - p) * 0.8)
                        }
                    }
                }
                .transition(.opacity)
            }
            Circle().fill(status == .live || status == .dialing ? Palette.accent : Palette.bubbleControl)
            if status == .live {
                TimelineView(.animation(minimumInterval: 1.0 / 30, paused: calm)) { t in
                    let s = t.date.timeIntervalSinceReferenceDate
                    HStack(spacing: 3) {
                        ForEach(0..<4, id: \.self) { i in
                            Capsule().fill(Palette.userText).frame(width: 3, height: bar(i, s))
                        }
                    }
                }
                .transition(.opacity)
            } else {
                Image(systemName: "phone.fill")
                    .font(.system(size: 18))
                    .foregroundStyle(status == .dialing ? Palette.userText : Palette.text)
                    .transition(.opacity)
            }
        }
        .frame(width: 44, height: 44)
        .accessibilityHidden(true)
    }

    private func bar(_ i: Int, _ s: Double) -> CGFloat {
        if calm { return 12 }
        let a = sin(s * 4 + Double(i) * 1.3), b = cos(s * 1.7 + Double(i))
        return 7 + 12 * abs(a * b)
    }
}
