import SwiftUI

/// 授权抽屉：连接之前，说清它能做什么、做不到什么
struct AuthSheet: View {
    @Environment(AgentStore.self) private var store
    @Environment(Shell.self) private var shell
    @Environment(\.dismiss) private var dismiss
    let id: String
    /// 这次就是为了它来的：哪一项，或者哪一种（read / write）
    var need: String?

    @State private var off: Set<String> = []
    @State private var values: [String: String] = [:]
    @State private var busy = false
    @State private var problem: AgentStore.ConnectProblem?
    @FocusState private var focus: String?

    private var connector: Connector? { store.connector(id) }

    private func missing(_ c: Connector) -> Bool {
        (c.setup?.fields ?? []).contains { $0.optional != true && value($0).trimmingCharacters(in: .whitespaces).isEmpty }
    }
    private func fits(_ p: AgentStore.ConnectProblem, _ c: Connector) -> Bool { c.setup?.fields.contains { $0.id == p.field } == true }
    private func value(_ f: SetupField) -> String { values[f.id] ?? f.value ?? "" }

    var body: some View {
        Group {
            if let c = connector { sheet(c) } else { Text("找不到这个服务。").foregroundStyle(Palette.textSecondary) }
        }
        .presentationDetents(connector?.setup == nil ? [.medium, .large] : [.large])
        .presentationDragIndicator(.visible)
        .interactiveDismissDisabled(busy)
        .onAppear {
            // 重新连接时照上次的来：你关掉过的权限不能悄悄又打开
            guard let c = connector, !c.granted.isEmpty else { return }
            off = Set(c.scopes.filter { !$0.isRequired && !c.granted.contains($0.id) && $0.id != need && $0.kind != need }.map(\.id))
        }
    }

    private func sheet(_ c: Connector) -> some View {
        ScrollViewReader { page in
            form(c)
                .onChange(of: focus) { _, now in if let now { show(now, page) } }
                .onChange(of: problem) { _, now in if let f = now?.field { show(f, page) } }
        }
    }

    /// 整格连同下面的原因都露出来，不被键盘和底下的按钮盖住。等键盘升好、原因写出来再量
    private func show(_ field: String, _ page: ScrollViewProxy) {
        Task {
            try? await Task.sleep(for: .milliseconds(380))
            withAnimation(Motion.morph) { page.scrollTo(field, anchor: UnitPoint(x: 0.5, y: 0.93)) }
        }
    }

    private func form(_ c: Connector) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 22) {
                VStack(spacing: 10) {
                    ConnectorIcon(icon: c.icon, size: 60)
                    Text(c.name).font(.title3.weight(.semibold)).foregroundStyle(Palette.text).accessibilityAddTraits(.isHeader)
                    Text(c.blurb).font(.subheadline).foregroundStyle(Palette.textSecondary).multilineTextAlignment(.center)
                }
                .frame(maxWidth: .infinity)

                if !c.scopes.isEmpty { scopes(c) }
                if let no = c.cannot {
                    note(no, "nosign")
                }
                if let s = c.setup { setup(s) }
                if c.usesLoginPage {
                    note("会打开 \(c.name) 官方的登录页，密码不经过这里", "lock.fill")
                }
                // 说得出是哪一格的，写在那一格下面
                if let problem, !fits(problem, c) { ProblemLine(text: problem.text) }
            }
            .padding(.horizontal, 24)
            .padding(.top, 28)
            .padding(.bottom, 32)
        }
        .scrollBounceBehavior(.basedOnSize)
        .scrollDismissesKeyboard(.interactively)
        .safeAreaBar(edge: .bottom) {
            Button { connect(c) } label: {
                HStack(spacing: 8) {
                    if busy { ProgressView().controlSize(.small).tint(Palette.userText) }
                    Text(busy ? "正在连接" : c.status == .on ? "去同意" : "连接 \(c.name)").font(.body.weight(.medium))
                }
            }
            .buttonStyle(PillStyle(kind: .strong, height: 50))
            .disabled(busy || missing(c))
            .accessibilityIdentifier("auth.connect")
            .padding(.horizontal, 24)
            .padding(.bottom, 8)
        }
        .animation(Motion.morph, value: problem)
        .sensoryFeedback(trigger: problem) { _, p in p == nil ? nil : .error }
    }

    private func scopes(_ c: Connector) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Text("让它能").font(.footnote).foregroundStyle(Palette.textSecondary).padding(.bottom, 4)
            ForEach(c.scopes) { s in
                Group {
                    if s.isRequired {
                        HStack(spacing: 10) {
                            scopeName(s, "一定要有")
                            Spacer(minLength: 8)
                            Image(systemName: "checkmark").font(.body.weight(.semibold)).foregroundStyle(Palette.accentText).accessibilityHidden(true)
                        }
                        .accessibilityElement(children: .combine)
                    } else {
                        Switch(isOn: Binding(get: { !off.contains(s.id) }, set: { on in if on { off.remove(s.id) } else { off.insert(s.id) } })) {
                            scopeName(s, s.isWrite ? "动手前会先问你" : nil)
                        }
                    }
                }
                .padding(.vertical, 8)
                .frame(minHeight: 48)
                if s.id != c.scopes.last?.id { Hairline() }
            }
        }
    }

    private func scopeName(_ s: Scope, _ note: String?) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(s.label).font(.body).foregroundStyle(Palette.text)
            if let note { Text(note).font(.footnote).foregroundStyle(Palette.textSecondary) }
        }
        .fixedSize(horizontal: false, vertical: true)
    }

    private func note(_ text: String, _ symbol: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Image(systemName: symbol).accessibilityHidden(true)
            Text(text).fixedSize(horizontal: false, vertical: true)
        }
        .font(.subheadline)
        .foregroundStyle(Palette.textSecondary)
        .accessibilityElement(children: .combine)
    }

    private func setup(_ s: ConnectorSetup) -> some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("先准备一下").font(.headline).foregroundStyle(Palette.text).accessibilityAddTraits(.isHeader)
            ForEach(Array(s.steps.enumerated()), id: \.offset) { i, step in
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                    Text("\(i + 1)").font(.subheadline.weight(.semibold)).monospacedDigit().foregroundStyle(Palette.textSecondary).frame(minWidth: 16)
                    Text(step).font(.subheadline).foregroundStyle(Palette.text).fixedSize(horizontal: false, vertical: true)
                }
                .accessibilityElement(children: .combine)
            }
            if let l = s.link, let url = URL(string: l.url) {
                Link(destination: url) {
                    Label(l.label, systemImage: "arrow.up.right").font(.subheadline.weight(.medium)).frame(minHeight: 44)
                }
                .tint(Palette.accentText)
            }
            ForEach(s.fields) { f in
                InputField(
                    title: f.label + (f.optional == true ? "（可以不填）" : ""), hint: f.placeholder ?? "", secret: f.secret == true, identifier: "auth.field.\(f.id)",
                    problem: problem?.field == f.id ? problem?.text : nil,
                    text: Binding(
                        get: { value(f) },
                        set: {
                            values[f.id] = $0
                            if problem?.field == f.id { problem = nil }
                        }))
                    .focused($focus, equals: f.id)
                    .id(f.id)
            }
        }
    }

    private func connect(_ c: Connector) {
        problem = nil
        busy = true
        shell.connecting.insert(c.id)
        let granted = c.scopes.filter { !off.contains($0.id) }.map(\.id)
        var fields: [String: String] = [:]
        for f in c.setup?.fields ?? [] where !value(f).isEmpty { fields[f.id] = value(f).trimmingCharacters(in: .whitespacesAndNewlines) }
        Task {
            let why = await store.connect(c.id, granted: granted, fields: fields)
            busy = false
            shell.connecting.remove(c.id)
            guard let why else { return dismiss() }
            problem = why
            if fits(why, c) { focus = why.field }
        }
    }
}

/// 标题在上、输入框在下的一栏
struct InputField: View {
    var title: String
    var hint = ""
    var secret = false
    var identifier = ""
    /// 这一格填错了什么
    var problem: String?
    @Binding var text: String

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(title).font(.footnote).foregroundStyle(Palette.textSecondary)
            Group {
                let prompt = Text(hint).foregroundStyle(Palette.textSecondary)
                if secret { SecureField(title, text: $text, prompt: prompt) } else { TextField(title, text: $text, prompt: prompt) }
            }
            .font(.body)
            .foregroundStyle(Palette.text)
            .tint(Palette.cursor)
            .textInputAutocapitalization(.never)
            .autocorrectionDisabled()
            .accessibilityIdentifier(identifier)
            .padding(.horizontal, 14)
            .frame(minHeight: 48)
            .background(Palette.bubbleControl, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            .overlay {
                if problem != nil { RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(Palette.danger, lineWidth: 1.5) }
            }
            if let problem { ProblemLine(text: problem).transition(.opacity) }
        }
    }
}
