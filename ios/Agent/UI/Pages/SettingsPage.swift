import PhotosUI
import SwiftUI
import UserNotifications

struct SettingsPage: View {
    @Environment(AgentStore.self) private var store
    @Environment(Shell.self) private var shell
    @State private var asksClear = false
    @State private var asksLeave = false
    @State private var asksForget = false

    private var linkText: String {
        switch store.link {
        case .online: "连着"
        case .connecting: "正在连接"
        case .offline: "没连上"
        case .unpaired: "还没配对"
        }
    }

    var body: some View {
        List {
            Section {
                NavigationLink { PersonaPage() } label: {
                    HStack(spacing: 14) {
                        AvatarView(size: 52)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(store.displayName).font(.headline).foregroundStyle(Palette.text)
                            Text("名字、头像、性格、怎么称呼你").font(.subheadline).foregroundStyle(Palette.textSecondary)
                        }
                    }
                }
                .rowStyle()
            }
            Section {
                NavigationLink { AIPage() } label: {
                    row("AI", store.ai.configured ? "\(store.ai.name) · \(store.ai.model)" : store.demo ? "演示" : "还没接")
                }
                .rowStyle()
                .accessibilityIdentifier("settings.ai")
                NavigationLink { ProactivePage() } label: { row("主动找你", Self.proactive(store.prefs.proactive)) }.rowStyle()
                NavigationLink { PushPage() } label: { row("推送", store.prefs.bark.isEmpty ? "只用本机通知" : "本机通知和 Bark") }.rowStyle()
            }
            Section {
                Button("退出所有网站的登录", role: .destructive) { asksForget = true }
                    .foregroundStyle(Palette.danger)
                    .rowStyle()
                    .accessibilityIdentifier("settings.forget")
                    .confirmationDialog("退出所有网站的登录？", isPresented: $asksForget, titleVisibility: .visible) {
                        Button("全部退出", role: .destructive) {
                            Task { if await store.forgetSites() { store.toast = .init(text: "都退出了。") } }
                        }
                    } message: { Text("浏览记录也会删掉，下次要重新登录。") }
            } header: { header("它的浏览器") }
            let loose = store.grants.filter { store.connector($0.connectorId) == nil }
            if !loose.isEmpty {
                Section {
                    ForEach(loose) { GrantRow(grant: $0) }
                } header: { header("你允许过的") }
            }
            Section {
                Toggle(isOn: Binding(get: { store.demo }, set: { store.setDemo($0) })) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("演示模式").foregroundStyle(Palette.text)
                        Text("AI 和连接器都是模拟的，随便点。").font(.footnote).foregroundStyle(Palette.textSecondary)
                    }
                }
                .tint(Palette.accent)
                .rowStyle()
                Button("清空对话", role: .destructive) { asksClear = true }
                    .foregroundStyle(Palette.danger)
                    .rowStyle()
                    .confirmationDialog("清空全部对话？", isPresented: $asksClear, titleVisibility: .visible) {
                        Button("清空", role: .destructive) {
                            store.clearChat()
                            shell.go(nil)
                        }
                    } message: { Text("清掉就找不回来了，别的都留着。") }
            } header: { header("对话") }
            Section {
                LabeledContent("地址") { Text(store.server?.url.absoluteString ?? "没有").textSelection(.enabled) }.rowStyle()
                LabeledContent("状态", value: linkText).rowStyle()
                LabeledContent("版本", value: store.version.isEmpty ? "不知道" : store.version).rowStyle()
                NavigationLink { DevicesPage() } label: { Text("配对过的设备").foregroundStyle(Palette.text) }.rowStyle()
                Button("换一台服务器") { asksLeave = true }
                    .foregroundStyle(Palette.text)
                    .rowStyle()
                    .confirmationDialog("和这台服务器断开？", isPresented: $asksLeave, titleVisibility: .visible) {
                        Button("断开", role: .destructive) {
                            shell.sheet = nil
                            store.unpair()
                        }
                    } message: { Text("对话都留在那边，以后还能连回去。") }
            } header: { header("服务器") }
        }
        .page("设置")
    }

    private func header(_ t: String) -> some View { Text(t).font(.footnote).foregroundStyle(Palette.textSecondary) }

    private func row(_ title: String, _ value: String) -> some View {
        LabeledContent {
            Text(value).foregroundStyle(Palette.textSecondary).multilineTextAlignment(.trailing)
        } label: {
            Text(title).foregroundStyle(Palette.text)
        }
    }

    static func proactive(_ v: String) -> String {
        switch v {
        case "off": "关"
        case "all": "全部"
        default: "只有重要的"
        }
    }
}

// MARK: - 配对过的设备

/// 手机丢了、换了，在这里取消配对，那台马上就进不来
private struct DevicesPage: View {
    @Environment(AgentStore.self) private var store
    @State private var devices: [Device]?
    @State private var problem: String?
    @State private var leaving: Device?

    var body: some View {
        List {
            Section {
                if let problem { ProblemLine(text: problem).rowStyle() }
                if devices == nil, problem == nil { ProgressView().frame(maxWidth: .infinity).rowStyle() }
                ForEach(devices ?? []) { d in
                    HStack(spacing: 12) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(d.name).font(.body).foregroundStyle(Palette.text)
                            Text(d.current == true ? "就是这台" : "\(Fmt.day(Date(ms: d.at)))配对").font(.footnote).foregroundStyle(Palette.textSecondary)
                        }
                        Spacer(minLength: 0)
                        if d.current != true {
                            Button("取消配对") { leaving = d }.buttonStyle(PillStyle(wide: false)).accessibilityLabel("取消配对 \(d.name)")
                        }
                    }
                    .rowStyle()
                }
            } footer: {
                Text("取消以后，要重新配对才能用。").foregroundStyle(Palette.textSecondary)
            }
        }
        .page("配对过的设备")
        .task { await load() }
        .confirmationDialog("取消配对「\(leaving?.name ?? "")」？", isPresented: Binding(get: { leaving != nil }, set: { if !$0 { leaving = nil } }), titleVisibility: .visible, presenting: leaving) { d in
            Button("取消配对", role: .destructive) {
                Task { if await store.removeDevice(d.id) { await load() } }
            }
            Button("先不", role: .cancel) {}
        }
    }

    private func load() async {
        do {
            devices = try await store.devices()
            problem = nil
        } catch { problem = (error as? APIError)?.message ?? APIError.offline.message }
    }
}

// MARK: - 它是谁

struct PersonaPage: View {
    @Environment(AgentStore.self) private var store
    @State private var name = ""
    @State private var callMe = ""
    @State private var tone = ""
    @State private var loaded = false
    @State private var picking = false
    @State private var photo: PhotosPickerItem?

    private let tones = ["简短直接，不说废话", "温柔一点，多关心我", "像老朋友，可以开玩笑"]

    var body: some View {
        List {
            Section {
                VStack(spacing: 12) {
                    AvatarView(size: 96)
                    HStack(spacing: 8) {
                        Button("换头像") { picking = true }.buttonStyle(PillStyle(wide: false))
                        if store.avatarPath != nil {
                            Button("用回默认") { store.setAvatar(nil) }.buttonStyle(PillStyle(wide: false))
                        }
                    }
                }
                .frame(maxWidth: .infinity)
            }
            .listRowBackground(Color.clear)
            .listRowSeparator(.hidden)

            Section { field("OpenSync", $name).accessibilityIdentifier("persona.name") } header: { header("它叫什么") }
            Section { field("你", $callMe) } header: { header("它怎么称呼你") }
            Section {
                field("想让它怎么说话，写在这里", $tone, lines: 3...8)
                ForEach(tones, id: \.self) { t in
                    Button { tone = t } label: {
                        HStack {
                            Text(t).font(.subheadline).foregroundStyle(Palette.text)
                            Spacer()
                            if tone == t { Image(systemName: "checkmark").foregroundStyle(Palette.accentText) }
                        }
                        .contentShape(.rect)
                    }
                    .accessibilityAddTraits(tone == t ? .isSelected : [])
                    .rowStyle()
                }
            } header: { header("性格和说话方式") } footer: {
                Text("改完自动存好。").foregroundStyle(Palette.textSecondary)
            }
        }
        .scrollDismissesKeyboard(.interactively)
        .page("它是谁")
        .photosPicker(isPresented: $picking, selection: $photo, matching: .images)
        .onChange(of: photo) { _, p in
            guard let p else { return }
            photo = nil
            Task {
                if let d = try? await p.loadTransferable(type: Data.self), let image = UIImage(data: d) {
                    store.setAvatar(image)
                } else {
                    store.toast = .init(text: "这张照片打不开，换一张试试。", isError: true)
                }
            }
        }
        .onAppear {
            guard !loaded else { return }
            loaded = true
            name = store.persona.name
            callMe = store.persona.callMe
            tone = store.persona.tone
        }
        .onDisappear(perform: save)
    }

    private func save() {
        guard loaded else { return }
        func changed(_ new: String, _ old: String) -> String? {
            let t = new.trimmingCharacters(in: .whitespacesAndNewlines)
            return t == old ? nil : t
        }
        let n = changed(name, store.persona.name), t = changed(tone, store.persona.tone), c = changed(callMe, store.persona.callMe)
        if n != nil || t != nil || c != nil { store.updatePersona(name: n, tone: t, callMe: c) }
    }

    private func header(_ t: String) -> some View { Text(t).font(.footnote).foregroundStyle(Palette.textSecondary) }

    private func field(_ hint: String, _ text: Binding<String>, lines: ClosedRange<Int> = 1...2) -> some View {
        TextField(hint, text: text, prompt: Text(hint).foregroundStyle(Palette.textSecondary), axis: .vertical)
            .lineLimit(lines)
            .foregroundStyle(Palette.text)
            .tint(Palette.cursor)
            .rowStyle()
    }
}

// MARK: - 主动找你

private struct ProactivePage: View {
    @Environment(AgentStore.self) private var store
    @State private var level = ""
    @State private var quiet = true
    @State private var from = Date.now
    @State private var to = Date.now
    @State private var loaded = false

    private let levels = [("off", "关", "只在你找它的时候说话"), ("important", "只有重要的", "赶时间的、会耽误事的才来找你"), ("all", "全部", "有新动静就告诉你")]

    var body: some View {
        List {
            Section {
                ForEach(levels, id: \.0) { id, title, note in
                    Button {
                        level = id
                        change(["proactive": id])
                    } label: {
                        HStack {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(title).font(.body).foregroundStyle(Palette.text)
                                Text(note).font(.subheadline).foregroundStyle(Palette.textSecondary)
                            }
                            Spacer()
                            if level == id { Image(systemName: "checkmark").font(.body.weight(.semibold)).foregroundStyle(Palette.accentText) }
                        }
                        .contentShape(.rect)
                    }
                    .accessibilityAddTraits(level == id ? .isSelected : [])
                    .rowStyle()
                }
            }
            Section {
                Switch("安静时段", isOn: Binding(get: { quiet }, set: { on in
                    quiet = on
                    change(["quiet": on])
                }))
                .rowStyle()
                if quiet {
                    DatePicker("从", selection: $from, displayedComponents: .hourAndMinute).rowStyle()
                    DatePicker("到", selection: $to, displayedComponents: .hourAndMinute).rowStyle()
                }
            } footer: {
                Text("你自己定的提醒照常响。").foregroundStyle(Palette.textSecondary)
            }
        }
        .environment(\.locale, Locale(identifier: "zh_CN"))
        .sensoryFeedback(.selection, trigger: level)
        .animation(Motion.morph, value: quiet)
        .page("主动找你")
        .onAppear {
            guard !loaded else { return }
            load()
            Task { loaded = true }
        }
        .onChange(of: from) { _, d in if loaded, Self.text(d) != store.prefs.quietFrom { change(["quietFrom": Self.text(d)]) } }
        .onChange(of: to) { _, d in if loaded, Self.text(d) != store.prefs.quietTo { change(["quietTo": Self.text(d)]) } }
    }

    private func load() {
        let p = store.prefs
        level = p.proactive
        quiet = p.quiet
        from = Self.time(p.quietFrom)
        to = Self.time(p.quietTo)
    }

    /// 先在本地变；没改成就变回服务器上的样子
    private func change(_ what: [String: Any]) {
        Task { if !(await store.updatePrefs(what)) { load() } }
    }

    private static func time(_ s: String) -> Date {
        let p = s.split(separator: ":").compactMap { Int($0) }
        return Calendar.current.date(bySettingHour: p.first ?? 23, minute: p.count > 1 ? p[1] : 0, second: 0, of: .now) ?? .now
    }

    private static func text(_ d: Date) -> String {
        let c = Calendar.current.dateComponents([.hour, .minute], from: d)
        return String(format: "%02d:%02d", c.hour ?? 0, c.minute ?? 0)
    }
}

// MARK: - 推送

private struct PushPage: View {
    @Environment(AgentStore.self) private var store
    @Environment(\.openURL) private var openURL
    @State private var bark = ""
    @State private var allowed: UNAuthorizationStatus?

    var body: some View {
        List {
            Section {
                HStack {
                    Text("本机通知").foregroundStyle(Palette.text)
                    Spacer()
                    switch allowed {
                    case .notDetermined?:
                        Button("打开") {
                            Task {
                                await store.allowNotifications()
                                await check()
                            }
                        }
                        .buttonStyle(PillStyle(wide: false))
                    case .denied?:
                        Button("去系统设置里打开") {
                            if let u = URL(string: UIApplication.openNotificationSettingsURLString) { openURL(u) }
                        }
                        .buttonStyle(PillStyle(wide: false))
                    case nil: EmptyView()
                    default: Text("已打开").foregroundStyle(Palette.textSecondary)
                    }
                }
                .rowStyle()
            } footer: {
                Text("提醒靠它准时响，断网也一样。").foregroundStyle(Palette.textSecondary)
            }
            Section {
                TextField("Bark", text: $bark, prompt: Text("Bark 推送地址").foregroundStyle(Palette.textSecondary))
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .keyboardType(.URL)
                    .tint(Palette.cursor)
                    .submitLabel(.done)
                    .rowStyle()
                if let u = URL(string: "https://apps.apple.com/app/bark-custom-notifications/id1403753865") {
                    Link("去 App Store 装 Bark", destination: u).rowStyle()
                }
            } header: {
                Text("App 关着时也想收到新消息").font(.footnote).foregroundStyle(Palette.textSecondary)
            } footer: {
                Text("装上 Bark，把它给的地址贴到这里。连上 Telegram 也能收到。").foregroundStyle(Palette.textSecondary)
            }
        }
        .page("推送")
        .onAppear { bark = store.prefs.bark }
        .onDisappear {
            let b = bark.trimmingCharacters(in: .whitespacesAndNewlines)
            if b != store.prefs.bark { Task { _ = await store.updatePrefs(["bark": b]) } }
        }
        .task { await check() }
    }

    private func check() async { allowed = await UNUserNotificationCenter.current().notificationSettings().authorizationStatus }
}
