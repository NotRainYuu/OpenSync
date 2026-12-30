import SwiftUI

/// 它在自己的浏览器里办一件事。在做、等你、你在弄、办完，都是这一张在变
struct BrowserCardView: View {
    @Environment(AgentStore.self) private var store
    @Environment(Shell.self) private var shell
    let item: Item
    let card: BrowserCard

    private var busy: Bool { store.acting.contains(item.id) }

    var body: some View {
        ZStack(alignment: .topLeading) {
            if card.isOver { over.transition(.opacity) } else { going.transition(.opacity) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .animation(Motion.morph, value: card)
        .onChange(of: card.status) { _, now in
            if now == .blocked, let b = card.block { announce(b.title) }
        }
    }

    // MARK: 办完了

    @ViewBuilder private var over: some View {
        if let shot = card.shot {
            Button { shell.open(.image(shot)) } label: { summary(shot).contentShape(.rect) }
                .buttonStyle(.plain)
                .accessibilityHint("看大图")
                .accessibilityIdentifier("card.browser.over")
        } else {
            summary(nil)
        }
    }

    private func summary(_ shot: String?) -> some View {
        HStack(spacing: 12) {
            if let shot {
                Shot(path: shot).frame(width: 44, height: 44).clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
            } else {
                ConnectorIcon(icon: "symbol:globe", size: 44)
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(card.title).font(.body).foregroundStyle(Palette.text).multilineTextAlignment(.leading)
                if !card.site.isEmpty { Text(card.site).font(.footnote).foregroundStyle(Palette.textSecondary).lineLimit(1) }
            }
            Spacer(minLength: 8)
            Text(card.status == .done ? "办完了" : "停了").font(.footnote).foregroundStyle(Palette.textSecondary).fixedSize()
        }
        .accessibilityElement(children: .combine)
    }

    // MARK: 还没完

    private var going: some View {
        VStack(alignment: .leading, spacing: 12) {
            header
            if let shot = card.shot {
                Button(action: look) {
                    Color.clear
                        .aspectRatio(16 / 10, contentMode: .fit)
                        .overlay { Shot(path: shot) }
                        .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
                        .overlay { RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(Palette.hairline, lineWidth: 1) }
                        .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .modifier(ZoomSource(id: item.id))
                .accessibilityLabel("网页画面，点开看")
                .accessibilityIdentifier("card.browser.shot")
                .transition(.opacity)
            }
            if let block = card.block {
                ask(block).transition(.opacity)
            } else if card.status == .working {
                ZStack(alignment: .leading) {
                    let step = card.step ?? "正在看网页"
                    if store.run.isBusy {
                        Shimmer(text: step).id(step).transition(.blurReplace)
                    } else {
                        Text(step).foregroundStyle(Palette.textSecondary)
                    }
                }
                .font(.subheadline)
                .transition(.opacity)
            }
            buttons
        }
    }

    private var header: some View {
        HStack(spacing: 10) {
            ConnectorIcon(icon: "symbol:globe", size: 28)
            VStack(alignment: .leading, spacing: 1) {
                // 等你的时候，「要你做什么」才是标题
                Text(card.title).font(card.status == .blocked ? .subheadline.weight(.medium) : .headline).foregroundStyle(Palette.text)
                if !card.site.isEmpty { Text(card.site).font(.footnote).foregroundStyle(Palette.textSecondary) }
            }
            .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 8)
            Text(who).font(.footnote).foregroundStyle(card.status == .blocked ? Palette.accentText : Palette.textSecondary).fixedSize()
        }
        .accessibilityElement(children: .combine)
    }

    private var who: String {
        switch card.status {
        case .blocked: "等你"
        case .user: "你在操作"
        default: "它在操作"
        }
    }

    private func ask(_ b: BrowserCard.Block) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            VStack(alignment: .leading, spacing: 4) {
                Text(card.status == .user ? "还差：\(b.title)" : b.title)
                    .font(card.status == .user ? .subheadline : .title3.weight(.semibold))
                    .foregroundStyle(Palette.text)
                    .accessibilityAddTraits(.isHeader)
                if let hint = b.hint { Text(hint).font(.subheadline).foregroundStyle(Palette.textSecondary) }
            }
            .fixedSize(horizontal: false, vertical: true)
            if let error = b.error { ProblemLine(text: error).transition(.opacity) }
            if b.kind == .code, card.status == .blocked { CodeEntry(id: item.id, block: b) }
        }
    }

    @ViewBuilder private var buttons: some View {
        switch card.status {
        case .blocked:
            VStack(spacing: 4) {
                HStack(spacing: 8) {
                    if card.block?.kind == .code {
                        openButton(strong: false)
                    } else {
                        Button("好了") { store.act(item.id, .resume) }
                            .buttonStyle(PillStyle())
                            .accessibilityIdentifier("card.browser.resume")
                        openButton(strong: true)
                    }
                }
                Button("先不做") { store.act(item.id, .skip) }
                    .buttonStyle(QuietTextStyle())
                    .frame(maxWidth: .infinity)
                    .accessibilityIdentifier("card.browser.skip")
            }
            .disabled(busy)
        case .user:
            HStack(spacing: 8) {
                openButton(strong: false)
                Button("交还给它") { store.giveBack() }
                    .buttonStyle(PillStyle(kind: .strong))
                    .accessibilityIdentifier("card.browser.give")
            }
        default:
            openButton(strong: false)
        }
    }

    private func openButton(strong: Bool) -> some View {
        Button(card.status == .working ? "看它操作" : "打开浏览器", action: look)
            .buttonStyle(PillStyle(kind: strong ? .strong : .quiet))
            // 没有小图时，画面从按钮长出来
            .modifier(ZoomSource(id: card.shot == nil ? item.id : "\(item.id)-button"))
            .accessibilityIdentifier("card.browser.open")
    }

    /// 在等你、或者你正在弄的，一打开就由你操作
    private func look() { shell.openLive(item.id, takes: card.status != .working) }
}

/// 网页小图，从顶上裁
private struct Shot: View {
    let path: String
    var body: some View {
        Color.clear
            .overlay(alignment: .top) { RemoteImage(path: path) { Palette.bubbleControl } }
            .background(Palette.bubbleControl)
            .clipped()
    }
}

/// 直接填验证码。卡片上和实时画面里是同一个
struct CodeEntry: View {
    @Environment(AgentStore.self) private var store
    @Environment(\.accessibilityReduceMotion) private var calm
    let id: Item.ID
    let block: BrowserCard.Block

    @State private var code = ""
    /// 已经送去的
    @State private var sent = ""
    @State private var waiting = false
    @State private var fails = 0
    @FocusState private var focused: Bool

    /// 正在往网页里填
    private var locked: Bool { waiting || block.isSending }

    var body: some View {
        HStack(spacing: 8) {
            TextField("验证码", text: $code, prompt: Text("验证码").foregroundStyle(Palette.placeholder))
                .font(.title3.weight(.medium))
                .monospacedDigit()
                .foregroundStyle(locked ? Palette.textSecondary : Palette.text)
                .tint(Palette.cursor)
                .keyboardType(.numberPad)
                .textContentType(.oneTimeCode)
                .focused($focused)
                .onSubmit { fill() }
                .padding(.horizontal, 14)
                .frame(minHeight: 44)
                .background(Palette.bubbleControl, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                .accessibilityIdentifier("browser.code")
            Button(action: fill) {
                ZStack {
                    Text("填进去").opacity(locked ? 0 : 1)
                    if locked { ProgressView().controlSize(.small).tint(Palette.userText) }
                }
            }
            .buttonStyle(PillStyle(kind: .strong, wide: false, height: 44))
            .disabled(code.count < 3 || locked)
            .accessibilityLabel(locked ? "正在填" : "填进去")
            .accessibilityIdentifier("browser.fill")
        }
        .modifier(Shake(animatableData: calm ? 0 : CGFloat(fails)))
        .sensoryFeedback(.error, trigger: fails)
        .onChange(of: code) { _, now in
            // 正在填的时候不能改，但键盘留着：没通过还要接着打
            let clean = locked ? sent : String(now.filter { $0.isLetter || $0.isNumber }.prefix(12))
            if clean != now { code = clean }
        }
        .onChange(of: block) { old, now in
            guard !now.isSending, old.isSending || old.error != now.error else { return }
            let mine = waiting
            waiting = false
            guard let why = now.error else { return }
            code = ""
            sent = ""
            // 卡片上和实时画面里各有一份，只有刚填的那一份晃
            guard mine else { return }
            focused = true
            withAnimation(.linear(duration: 0.4)) { fails += 1 }
            announce(why)
        }
        // 服务器没有回音，也不能一直锁着
        .task(id: waiting) {
            guard waiting else { return }
            try? await Task.sleep(for: .seconds(30))
            if !Task.isCancelled { waiting = false }
        }
    }

    private func fill() {
        guard code.count >= 3, !locked else { return }
        sent = code
        waiting = true
        store.act(id, .code(code)) { waiting = false }
    }
}

/// 左右晃几下
private struct Shake: GeometryEffect {
    var animatableData: CGFloat
    func effectValue(size: CGSize) -> ProjectionTransform {
        ProjectionTransform(CGAffineTransform(translationX: 6 * sin(animatableData * .pi * 6), y: 0))
    }
}
