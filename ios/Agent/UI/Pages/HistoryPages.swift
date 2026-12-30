import SwiftUI

// MARK: - 活动

struct ActivityPage: View {
    @Environment(AgentStore.self) private var store
    @Environment(Shell.self) private var shell

    private var days: [(day: Date, items: [Activity])] {
        let cal = Calendar.current
        let groups = Dictionary(grouping: store.activities) { cal.startOfDay(for: Date(ms: $0.at)) }
        return groups.keys.sorted(by: >).map { d in (day: d, items: groups[d]!.sorted { $0.at > $1.at }) }
    }

    var body: some View {
        List {
            ForEach(days, id: \.day) { d in
                Section {
                    ForEach(d.items) { a in
                        if let item = a.itemId {
                            Button {
                                shell.go(nil)
                                store.focusedItem = item
                            } label: { ActivityRow(activity: a, jumps: true) }
                            .accessibilityHint("跳到对话里那一条")
                            .rowStyle()
                        } else {
                            ActivityRow(activity: a, jumps: false).rowStyle()
                        }
                    }
                } header: {
                    Text(Fmt.day(d.day)).font(.footnote).foregroundStyle(Palette.textSecondary)
                }
            }
        }
        .overlay {
            if store.activities.isEmpty {
                EmptyPage(symbol: "clock.arrow.circlepath", title: "还没有记录", text: "它看过什么、改过什么，都会记在这里。", action: "去跟它说句话") {
                    shell.go(nil)
                }
            }
        }
        .page("活动", root: true)
    }
}

private struct ActivityRow: View {
    @Environment(AgentStore.self) private var store
    let activity: Activity
    let jumps: Bool

    private var symbol: String {
        switch activity.kind {
        case "write": "pencil"
        case "call": "phone.fill"
        case "perm": "key.fill"
        case "remind": "bell.fill"
        case "error": "exclamationmark.triangle.fill"
        default: "magnifyingglass"
        }
    }

    var body: some View {
        HStack(spacing: 12) {
            if let c = store.connector(activity.connectorId) {
                ConnectorIcon(icon: c.icon, size: 36)
            } else {
                Image(systemName: symbol)
                    .font(.system(size: 16))
                    .foregroundStyle(activity.kind == "error" ? Palette.danger : Palette.text)
                    .frame(width: 36, height: 36)
                    .background(Palette.bubbleControl, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                    .accessibilityHidden(true)
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(activity.title).font(.body).foregroundStyle(Palette.text).multilineTextAlignment(.leading)
                if let d = activity.detail { Text(d).font(.subheadline).foregroundStyle(Palette.textSecondary).multilineTextAlignment(.leading) }
            }
            .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 4)
            Text(Fmt.clock(Date(ms: activity.at))).font(.footnote).monospacedDigit().foregroundStyle(Palette.textSecondary)
            if jumps {
                Image(systemName: "chevron.right").font(.footnote.weight(.semibold)).foregroundStyle(Palette.textSecondary).accessibilityHidden(true)
            }
        }
        .contentShape(.rect)
        .accessibilityElement(children: .combine)
    }
}

// MARK: - 记忆

struct MemoryPage: View {
    @Environment(AgentStore.self) private var store
    @State private var editing: Edit?

    private struct Edit: Identifiable {
        var id: String
        var text = ""
    }

    var body: some View {
        List {
            Section {
                ForEach(store.memories) { m in
                    Button { editing = Edit(id: m.id, text: m.text) } label: {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(m.text).font(.body).foregroundStyle(Palette.text).multilineTextAlignment(.leading)
                            Text(m.from).font(.footnote).foregroundStyle(Palette.textSecondary)
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .contentShape(.rect)
                    }
                    .accessibilityHint("改这一条")
                    .rowStyle()
                    .swipeActions(edge: .trailing) {
                        Button("删除", systemImage: "trash", role: .destructive) { store.deleteMemory(m.id) }
                    }
                }
            } header: {
                if !store.memories.isEmpty {
                    Text("它记住的都在这里，你随时能改。").font(.subheadline).foregroundStyle(Palette.textSecondary).padding(.bottom, 4)
                }
            }
            if !store.memories.isEmpty {
                Section {
                    Button { editing = Edit(id: "new") } label: { Label("加一条", systemImage: "plus") }.foregroundStyle(Palette.text).rowStyle()
                }
            }
        }
        .overlay {
            if store.memories.isEmpty {
                EmptyPage(symbol: "bookmark", title: "还没有记住什么", text: "你的习惯和喜好，说过一次它就记下来。", action: "先告诉它一件事") {
                    editing = Edit(id: "new")
                }
            }
        }
        .page("记忆", root: true)
        .sheet(item: $editing) { e in
            MemoryEditor(text: e.text, isNew: e.id == "new") { new in
                if e.id == "new" { store.addMemory(new) } else { store.updateMemory(e.id, new) }
            } delete: {
                store.deleteMemory(e.id)
            }
        }
    }
}

private struct MemoryEditor: View {
    @Environment(\.dismiss) private var dismiss
    @State var text: String
    let isNew: Bool
    let save: @MainActor (String) -> Void
    let delete: @MainActor () -> Void
    @FocusState private var focused: Bool

    private var trimmed: String { text.trimmingCharacters(in: .whitespacesAndNewlines) }

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("内容", text: $text, prompt: Text("咖啡喝无糖的").foregroundStyle(Palette.textSecondary), axis: .vertical)
                        .lineLimit(2...8)
                        .tint(Palette.cursor)
                        .focused($focused)
                        .rowStyle()
                }
                if !isNew {
                    Section {
                        Button("忘掉这一条", role: .destructive) {
                            delete()
                            dismiss()
                        }
                        .foregroundStyle(Palette.danger)
                        .rowStyle()
                    }
                }
            }
            .scrollContentBackground(.hidden)
            .navigationTitle(isNew ? "告诉它一件事" : "改这一条")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button { dismiss() } label: { Image(systemName: "xmark") }.tint(Palette.text).accessibilityLabel("关闭")
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Button {
                        save(trimmed)
                        dismiss()
                    } label: {
                        Text("存好").foregroundStyle(trimmed.isEmpty ? Palette.textSecondary : Palette.userText)
                    }
                    .buttonStyle(.glassProminent)
                    .tint(Palette.accent)
                    .disabled(trimmed.isEmpty)
                }
            }
        }
        .presentationDetents([.medium])
        .presentationBackground(Palette.background)
        .onAppear { focused = isNew }
    }
}
