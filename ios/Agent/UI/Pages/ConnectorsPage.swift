import SwiftUI

struct ConnectorsPage: View {
    @Environment(AgentStore.self) private var store
    @State private var query = ""

    private var found: [Connector] {
        let q = query.trimmingCharacters(in: .whitespaces)
        guard !q.isEmpty else { return store.connectors }
        return store.connectors.filter { c in
            ([c.name, c.blurb, c.category] + c.can).contains { $0.localizedCaseInsensitiveContains(q) }
        }
    }

    /// 过期的排最前，再是已连接的
    private var mine: [Connector] {
        found.filter { !$0.isHandoff && $0.status != .off }.sorted { ($0.status == .expired ? 0 : 1) < ($1.status == .expired ? 0 : 1) }
    }

    private var groups: [(name: String, items: [Connector])] {
        var out: [(name: String, items: [Connector])] = []
        for c in found where c.isHandoff || c.status == .off {
            if let i = out.firstIndex(where: { $0.name == c.category }) { out[i].items.append(c) } else { out.append((c.category, [c])) }
        }
        return out
    }

    var body: some View {
        List {
            if !mine.isEmpty { section("已连接", mine) }
            ForEach(groups, id: \.name) { g in section(g.name, g.items) }
            if found.isEmpty {
                Text("没有叫「\(query)」的，可以自己添加。").font(.subheadline).foregroundStyle(Palette.textSecondary).rowStyle()
            }
            Section {
                NavigationLink { AddServicePage() } label: {
                    HStack(spacing: 12) {
                        Image(systemName: "plus")
                            .font(.system(size: 17, weight: .medium))
                            .frame(width: 40, height: 40)
                            .background(Palette.bubbleControl, in: RoundedRectangle(cornerRadius: 9, style: .continuous))
                            .accessibilityHidden(true)
                        VStack(alignment: .leading, spacing: 2) {
                            Text("添加自己的服务").font(.body).foregroundStyle(Palette.text)
                            Text("任何支持 MCP 的服务").font(.subheadline).foregroundStyle(Palette.textSecondary)
                        }
                    }
                }
                .rowStyle()
                .accessibilityIdentifier("connectors.add")
            }
        }
        // 系统默认把搜索放在最底下，那里是标签栏
        .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: "找服务")
        .page("连接器", root: true)
    }

    private func section(_ title: String, _ items: [Connector]) -> some View {
        Section {
            ForEach(items) { c in
                NavigationLink { ConnectorPage(id: c.id) } label: { ConnectorRow(connector: c) }
                    .rowStyle()
                    .accessibilityIdentifier("connector.\(c.id)")
            }
        } header: {
            Text(title).font(.footnote).foregroundStyle(Palette.textSecondary)
        }
    }
}

private struct ConnectorRow: View {
    @Environment(\.dynamicTypeSize) private var type
    @Environment(Shell.self) private var shell
    let connector: Connector

    var body: some View {
        let layout = type.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 6)) : AnyLayout(HStackLayout(spacing: 12))
        layout {
            ConnectorIcon(icon: connector.icon, size: 40)
            VStack(alignment: .leading, spacing: 2) {
                Text(connector.name).font(.body).foregroundStyle(Palette.text)
                Text(connector.blurb).font(.subheadline).foregroundStyle(Palette.textSecondary)
            }
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity, alignment: .leading)
            status
        }
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder private var status: some View {
        if connector.isHandoff {
            Text("可以用").font(.footnote).foregroundStyle(Palette.textSecondary)
        } else {
            switch connector.status {
            case .on:
                HStack(spacing: 4) {
                    Image(systemName: "checkmark").font(.caption.weight(.semibold))
                    Text("已连接")
                }
                .font(.footnote)
                .foregroundStyle(Palette.textSecondary)
            case .connecting where shell.connecting.contains(connector.id): ProgressView().controlSize(.small)
            case .expired:
                HStack(spacing: 5) {
                    Circle().fill(Palette.unread).frame(width: 7, height: 7)
                    Text("重新连接")
                }
                .font(.footnote.weight(.medium))
                .foregroundStyle(Palette.text)
            // 别的设备连到一半的，这里照样能连
            case .off, .connecting: EmptyView()
            }
        }
    }
}

// MARK: - 详情

struct ConnectorPage: View {
    @Environment(AgentStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    let id: String
    @State private var authorizing: Auth?
    /// 抽屉关过几次。没加成的权限，开关要拨回去
    @State private var round = 0
    @State private var asksOff = false
    @State private var asksDelete = false

    /// 打开授权抽屉。need 是在开关那里要加的权限
    private struct Auth: Identifiable {
        var need: String?
        var id: String { need ?? "" }
    }

    var body: some View {
        Group {
            if let c = store.connector(id) { list(c) } else { Color.clear.onAppear { dismiss() } }
        }
        .page(store.connector(id)?.name ?? "")
        .sheet(item: $authorizing, onDismiss: { round += 1 }) { AuthSheet(id: id, need: $0.need) }
    }

    private func list(_ c: Connector) -> some View {
        List {
            Section {
                VStack(spacing: 10) {
                    ConnectorIcon(icon: c.icon, size: 68)
                    Text(c.blurb).font(.subheadline).foregroundStyle(Palette.textSecondary).multilineTextAlignment(.center)
                    if c.isHandoff {
                        Text("可以用，不用登录").font(.footnote).foregroundStyle(Palette.textSecondary)
                    } else if c.status == .on {
                        Text(["已连接", c.account].compactMap { $0 }.joined(separator: " · ")).font(.footnote).foregroundStyle(Palette.textSecondary)
                    }
                }
                .frame(maxWidth: .infinity)
                if c.status == .expired { ProblemLine(text: c.error ?? "登录过期了，要重新连。").rowStyle() }
                if !c.isHandoff, c.status != .on {
                    Button(c.status == .expired ? "重新连接" : "连接 \(c.name)") { authorizing = Auth() }
                        .buttonStyle(PillStyle(kind: .strong, height: 44))
                        .accessibilityIdentifier("connector.connect")
                }
            }
            .listRowBackground(Color.clear)
            .listRowSeparator(.hidden)

            Section {
                ForEach(c.can, id: \.self) { t in line(t, "checkmark", Palette.success) }
                if let no = c.cannot { line(no, "nosign", Palette.textSecondary) }
            } header: { header("能做什么") }

            if c.status == .on, !c.isHandoff {
                Controls(connector: c, round: round) { authorizing = Auth(need: $0) }
            }

            let grants = store.grants.filter { $0.connectorId == c.id }
            if !grants.isEmpty {
                Section {
                    ForEach(grants) { GrantRow(grant: $0) }
                } header: { header("你允许过的") }
            }

            if c.status == .on || c.status == .expired, !c.isHandoff {
                Section {
                    Button("断开 \(c.name)", role: .destructive) { asksOff = true }
                        .foregroundStyle(Palette.danger)
                        .rowStyle()
                        .confirmationDialog("断开 \(c.name)？", isPresented: $asksOff, titleVisibility: .visible) {
                            Button("断开", role: .destructive) { store.disconnect(c.id) }
                        } message: { Text("随时能再连。") }
                }
            }
            if c.isCustom {
                Section {
                    Button("删掉这个服务", role: .destructive) { asksDelete = true }
                        .foregroundStyle(Palette.danger)
                        .rowStyle()
                        .confirmationDialog("删掉 \(c.name)？", isPresented: $asksDelete, titleVisibility: .visible) {
                            Button("删掉", role: .destructive) { store.removeService(c.id) }
                        }
                }
            }
        }
    }

    private func header(_ t: String) -> some View { Text(t).font(.footnote).foregroundStyle(Palette.textSecondary) }

    private func line(_ t: String, _ symbol: String, _ color: Color) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            Image(systemName: symbol).font(.footnote.weight(.semibold)).foregroundStyle(color).frame(width: 18).accessibilityHidden(true)
            Text(t).font(.body).foregroundStyle(Palette.text)
        }
        .rowStyle()
    }
}

/// 开关先在本地变，再等服务器确认
private struct Controls: View {
    @Environment(AgentStore.self) private var store
    let connector: Connector
    let round: Int
    /// 这个权限要到对方的登录页上加
    let ask: @MainActor (String) -> Void
    @State private var granted: Set<String> = []
    @State private var asks = false
    @State private var events = false

    var body: some View {
        Group {
            if !connector.scopes.isEmpty {
                Section {
                    ForEach(connector.scopes) { s in
                        if s.isRequired {
                            HStack {
                                Text(s.label).foregroundStyle(Palette.text)
                                Spacer()
                                Text("一定要有").font(.footnote).foregroundStyle(Palette.textSecondary)
                            }
                            .rowStyle()
                        } else {
                            Switch(s.label, isOn: Binding(get: { granted.contains(s.id) }, set: { set(s.id, $0) })).rowStyle()
                        }
                    }
                } header: { Text("让它能").font(.footnote).foregroundStyle(Palette.textSecondary) }
            }
            Section {
                Switch("每次都问我", isOn: Binding(get: { asks }, set: { on in
                    asks = on
                    change { await store.updateConnector(connector.id, ask: on ? "always" : "some") }
                }))
                .rowStyle()
                if let e = connector.event {
                    Switch("有\(e)时告诉我", isOn: Binding(get: { events }, set: { on in
                        events = on
                        change { await store.updateConnector(connector.id, events: on) }
                    }))
                    .rowStyle()
                }
            } footer: {
                Text(asks ? "看东西也会先问你。" : "只有要改动、要发出去时才问你。").font(.footnote).foregroundStyle(Palette.textSecondary)
            }
        }
        .font(.body)
        .onChange(of: connector, initial: true) { _, c in load(c) }
        .onChange(of: round) { load(store.connector(connector.id) ?? connector) }
    }

    private func load(_ c: Connector) {
        granted = Set(c.granted)
        asks = c.ask == "always"
        events = c.events
    }

    /// 没改成就拨回服务器上的样子
    private func change(_ send: @escaping @MainActor () async -> Bool) {
        Task { if !(await send()), let c = store.connector(connector.id) { load(c) } }
    }

    private func set(_ id: String, _ on: Bool) {
        if on { granted.insert(id) } else { granted.remove(id) }
        // 多要一种权限，得对方也点头：直接去登录页加，不用先断开
        if on, !connector.granted.contains(id), connector.usesLoginPage, connector.route == "direct", !store.demo { return ask(id) }
        let now = connector.scopes.map(\.id).filter { granted.contains($0) }
        change { await store.updateConnector(connector.id, granted: now) }
    }
}

struct GrantRow: View {
    @Environment(AgentStore.self) private var store
    let grant: Grant
    var body: some View {
        HStack {
            Text(grant.label).font(.body).foregroundStyle(Palette.text)
            Spacer(minLength: 8)
            Button("收回") { store.revokeGrant(grant.key) }
                .buttonStyle(PillStyle(wide: false))
                .accessibilityLabel("收回：\(grant.label)")
        }
        .rowStyle()
    }
}

// MARK: - 自己的服务

private struct AddServicePage: View {
    @Environment(AgentStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var name = ""
    @State private var url = ""
    @State private var token = ""
    @State private var busy = false
    @State private var problem: String?

    private var ready: Bool { !name.trimmingCharacters(in: .whitespaces).isEmpty && url.contains("://") }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                Text("填上支持 MCP 的服务地址，它就能用。每一步都会先问你。")
                    .font(.subheadline).foregroundStyle(Palette.textSecondary)
                InputField(title: "叫什么", hint: "家里的笔记", text: $name)
                InputField(title: "地址", hint: "https://example.com/mcp", text: $url).keyboardType(.URL)
                InputField(title: "访问令牌（可以不填）", hint: "对方给你的一串字符", secret: true, text: $token)
                if let problem { ProblemLine(text: problem) }
                Button(action: add) {
                    HStack(spacing: 8) {
                        if busy { ProgressView().controlSize(.small).tint(Palette.userText) }
                        Text(busy ? "正在试着连" : "添加")
                    }
                }
                .buttonStyle(PillStyle(kind: .strong, height: 50))
                .disabled(!ready || busy)
            }
            .padding(20)
            .frame(maxWidth: 560)
            .frame(maxWidth: .infinity)
        }
        .scrollDismissesKeyboard(.interactively)
        .page("添加自己的服务")
    }

    private func add() {
        busy = true
        problem = nil
        Task {
            do {
                _ = try await store.addService(
                    name: name.trimmingCharacters(in: .whitespaces), url: url.trimmingCharacters(in: .whitespaces), token: token)
                store.toast = .init(text: "加好了，在连接器里能看到它。")
                dismiss()
            } catch {
                problem = error.localizedDescription
            }
            busy = false
        }
    }
}
