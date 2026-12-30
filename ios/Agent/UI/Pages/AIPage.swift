import SwiftUI

/// 接哪一家 AI。先测试，再保存
struct AIPage: View {
    @Environment(AgentStore.self) private var store
    @Environment(Shell.self) private var shell
    @State private var preset = ""
    @State private var model = ""
    @State private var baseUrl = ""
    @State private var key = ""
    @State private var effort = "low"
    @State private var models: [String] = []
    @State private var loaded = false
    @State private var testing = false
    @State private var saving = false
    @State private var listing = false
    /// 找模型的结果，写在那个按钮下面
    @State private var listNote: (ok: Bool, text: String)?
    @State private var result: AiTestResult?
    @State private var problem: String?
    /// 第几次问的。晚到的回答对不上号，就不要了
    @State private var asked = 0
    @State private var listed = 0
    @FocusState private var typing: Bool

    private static let efforts = [("none", "不想"), ("low", "想一下"), ("high", "多想想"), ("max", "想到底")]

    private var choices: [AiPreset] { store.ai.presets.filter { $0.api != "demo" } }
    private var chosen: AiPreset? { choices.first { $0.id == preset } }
    /// 这一家以前存过密钥
    private var hasKey: Bool { hadKey && Self.host(baseUrl) == Self.host(store.ai.baseUrl) }
    private var hadKey: Bool { store.ai.preset == preset && !store.ai.keyHint.isEmpty }
    /// 密钥和地址绑在一起：换了地址，服务器不会把旧密钥发过去
    private static func host(_ s: String) -> String { URL(string: s).map { "\($0.host() ?? ""):\($0.port ?? 0)" } ?? "" }
    private var keyHint: String {
        hasKey ? "已经存了，尾号 \(store.ai.keyHint)" : hadKey ? "换了地址，密钥要重新填" : chosen?.needsKey == true ? "粘贴密钥" : "密钥（可以不填）"
    }
    /// 测试是按这几样去问的。改过以后，之前测的就不算数，晚到的回答也不要
    private var form: [String] { [preset, baseUrl, key, model, effort] }
    private var ready: Bool {
        chosen != nil && !model.trimmingCharacters(in: .whitespaces).isEmpty && !baseUrl.isEmpty && (chosen?.needsKey != true || hasKey || !key.isEmpty)
    }
    private var known: [String] { models.isEmpty ? chosen?.models ?? [] : models }

    var body: some View {
        List {
            if let e = store.ai.lastError { ProblemLine(text: e.message).rowStyle() }

            Section {
                ForEach(choices) { p in
                    Button { choose(p) } label: {
                        HStack {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(p.name).font(.body).foregroundStyle(Palette.text)
                                if let n = p.note { Text(n).font(.footnote).foregroundStyle(Palette.textSecondary) }
                            }
                            Spacer()
                            if preset == p.id { Image(systemName: "checkmark").font(.body.weight(.semibold)).foregroundStyle(Palette.accentText) }
                        }
                        .contentShape(.rect)
                    }
                    .accessibilityAddTraits(preset == p.id ? .isSelected : [])
                    .accessibilityIdentifier("ai.preset.\(p.id)")
                    .rowStyle()
                }
            } header: { header("用哪一家") }

            if let p = chosen {
                Section {
                    if p.id == "custom" || p.baseUrl.isEmpty || baseUrl != p.baseUrl {
                        input("https://api.example.com/v1", $baseUrl).keyboardType(.URL).accessibilityLabel("接口地址")
                    }
                    SecureField("密钥", text: $key, prompt: Text(keyHint).foregroundStyle(Palette.textSecondary))
                        .focused($typing)
                        .tint(Palette.cursor)
                        .foregroundStyle(Palette.text)
                        .rowStyle()
                        .accessibilityIdentifier("ai.key")
                    if let k = p.keyUrl, let url = URL(string: k) { Link("去 \(p.name) 拿密钥", destination: url).rowStyle() }
                } header: { header("密钥") } footer: {
                    Text("密钥存在你自己的服务器上，这台手机里不留。").foregroundStyle(Palette.textSecondary)
                }

                Section {
                    HStack(spacing: 8) {
                        input("模型名字", $model).accessibilityIdentifier("ai.model")
                        if !known.isEmpty {
                            Menu {
                                ForEach(known, id: \.self) { m in Button(m) { model = m } }
                            } label: {
                                Image(systemName: "chevron.up.chevron.down").font(.subheadline).frame(width: 44, height: 36).contentShape(.rect)
                            }
                            .foregroundStyle(Palette.text)
                            .accessibilityLabel("选一个模型")
                        }
                    }
                    .rowStyle()
                    Button { Task { await list() } } label: {
                        HStack(spacing: 8) {
                            Text("看看有哪些模型")
                            if listing { ProgressView().controlSize(.small) }
                        }
                    }
                    .foregroundStyle(Palette.accentText)
                    .disabled(listing || baseUrl.isEmpty || (p.needsKey && !hasKey && key.isEmpty))
                    .accessibilityIdentifier("ai.models")
                    .rowStyle()
                    if let n = listNote {
                        Group {
                            if n.ok { Text(n.text).font(.subheadline).foregroundStyle(Palette.textSecondary) } else { ProblemLine(text: n.text) }
                        }
                        .accessibilityIdentifier("ai.models.note")
                        .rowStyle()
                    }
                } header: { header("模型") }

                Section {
                    Picker("想多深", selection: $effort) {
                        ForEach(Self.efforts, id: \.0) { Text($0.1).tag($0.0) }
                    }
                    .pickerStyle(.segmented)
                    .rowStyle()
                } header: { header("想多深") } footer: {
                    Text("越深越慢、越花钱。平时「想一下」就够。").foregroundStyle(Palette.textSecondary)
                }

                if result != nil || problem != nil {
                    Section {
                        if let result { ResultView(result: result).rowStyle() }
                        if let problem { ProblemLine(text: problem).rowStyle() }
                    }
                }

                Section {
                    VStack(spacing: 10) {
                        Button { Task { await test() } } label: {
                            HStack(spacing: 8) {
                                if testing { ProgressView().controlSize(.small).tint(Palette.text) }
                                Text(testing ? "正在测试" : "测试一下")
                            }
                        }
                        .buttonStyle(PillStyle(height: 48))
                        .disabled(!ready || testing || saving)
                        .accessibilityIdentifier("ai.test")
                        Button { Task { await save() } } label: {
                            HStack(spacing: 8) {
                                if saving { ProgressView().controlSize(.small).tint(Palette.userText) }
                                Text("就用这个")
                            }
                        }
                        .buttonStyle(PillStyle(kind: .strong, height: 48))
                        .disabled(!ready || testing || saving)
                        .accessibilityIdentifier("ai.save")
                    }
                    .listRowInsets(EdgeInsets())
                    .listRowBackground(Color.clear)
                    .listRowSeparator(.hidden)
                }
            }
        }
        .animation(Motion.morph, value: preset)
        .animation(Motion.morph, value: result)
        .scrollDismissesKeyboard(.interactively)
        .sensoryFeedback(trigger: result) { _, r in r.map { $0.ok ? .success : .error } }
        .page("AI")
        .onAppear(perform: load)
        .onChange(of: form) {
            asked += 1
            testing = false
            result = nil
            problem = nil
        }
        .onChange(of: [preset, baseUrl]) {
            listed += 1
            listing = false
            models = []
            listNote = nil
        }
    }

    private func header(_ t: String) -> some View { Text(t).font(.footnote).foregroundStyle(Palette.textSecondary) }

    private func input(_ hint: String, _ text: Binding<String>) -> some View {
        TextField(hint, text: text, prompt: Text(hint).foregroundStyle(Palette.textSecondary))
            .focused($typing)
            .textInputAutocapitalization(.never)
            .autocorrectionDisabled()
            .foregroundStyle(Palette.text)
            .tint(Palette.cursor)
            .rowStyle()
    }

    private func load() {
        guard !loaded else { return }
        loaded = true
        let ai = store.ai
        effort = ai.effort
        if ai.configured, choices.contains(where: { $0.id == ai.preset }) {
            preset = ai.preset
            model = ai.model
            baseUrl = ai.baseUrl
        } else if let first = choices.first {
            choose(first)
        }
    }

    private func choose(_ p: AiPreset) {
        guard p.id != preset else { return }
        preset = p.id
        let saved = store.ai.preset == p.id && store.ai.configured
        baseUrl = saved ? store.ai.baseUrl : p.baseUrl
        model = saved ? store.ai.model : p.models.first ?? ""
        key = ""
    }

    private func test() async {
        typing = false
        testing = true
        problem = nil
        result = nil
        asked += 1
        let turn = asked
        var got: AiTestResult?, why: String?
        do { got = try await store.testAI(preset: preset, model: model, baseUrl: baseUrl, apiKey: key, effort: effort) } catch { why = error.localizedDescription }
        guard turn == asked else { return }
        testing = false
        result = got
        problem = why
        if let got { announce(got.message) }
    }

    private func list() async {
        // 键盘收起来，不然结果被它挡着
        typing = false
        listing = true
        listNote = nil
        listed += 1
        let turn = listed
        var found: [String] = [], why: String?
        do { found = try await store.listModels(preset: preset, baseUrl: baseUrl, apiKey: key) } catch { why = error.localizedDescription }
        guard turn == listed else { return }
        listing = false
        models = found
        if model.isEmpty { model = found.first ?? "" }
        let note = why ?? (found.isEmpty ? "这家没有给出模型列表，自己填名字就行。" : "找到 \(found.count) 个，点上面右边的箭头挑。")
        listNote = (!found.isEmpty, note)
        announce(note)
    }

    private func save() async {
        saving = true
        problem = nil
        do {
            try await store.saveAI(preset: preset, model: model, baseUrl: baseUrl, apiKey: key, effort: effort)
            // 接上真的 AI 了，就不用再演示
            if store.demo { store.setDemo(false) }
            store.toast = .init(text: "接上了 \(chosen?.name ?? "AI")。")
            shell.sheet = nil
        } catch { problem = error.localizedDescription }
        saving = false
    }
}

private struct ResultView: View {
    let result: AiTestResult
    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if result.ok {
                DoneLine(text: result.message, note: result.ms.map { "用了 \(Int($0)) 毫秒" })
            } else {
                ProblemLine(text: result.message)
            }
            ForEach(Array(result.checks.enumerated()), id: \.offset) { _, c in
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Image(systemName: c.ok ? "checkmark" : "xmark")
                        .font(.footnote.weight(.bold))
                        .foregroundStyle(c.ok ? Palette.success : Palette.danger)
                        .frame(width: 18)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(c.label).font(.subheadline).foregroundStyle(Palette.text)
                        if let d = c.detail { Text(d).font(.footnote).foregroundStyle(Palette.textSecondary) }
                    }
                }
                .accessibilityElement(children: .ignore)
                .accessibilityLabel("\(c.label)，\(c.ok ? "可以" : "不行")。\(c.detail ?? "")")
            }
        }
        .padding(.vertical, 4)
    }
}
