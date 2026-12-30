import SwiftUI

struct UpcomingPage: View {
    @Environment(AgentStore.self) private var store
    @State private var editing: Edit?

    private struct Edit: Identifiable {
        var id: String
        var reminder: Reminder?
    }

    private var groups: [(name: String, items: [Reminder])] {
        let cal = Calendar.current
        let live = store.reminders.filter { !$0.isDone }.sorted { $0.at < $1.at }
        let timed = live.filter { $0.kind == .time || $0.kind == .task }
        let today = timed.filter { cal.isDateInToday($0.date) || $0.date < .now }
        let tomorrow = timed.filter { cal.isDateInTomorrow($0.date) }
        let later = timed.filter { r in !today.contains { $0.id == r.id } && !tomorrow.contains { $0.id == r.id } }
        let watching = live.filter { $0.kind == .watch || $0.kind == .event }
        return [("今天", today), ("明天", tomorrow), ("以后", later), ("正在盯着", watching)].filter { !$0.1.isEmpty }.map { (name: $0.0, items: $0.1) }
    }

    var body: some View {
        List {
            ForEach(groups, id: \.name) { g in
                Section {
                    ForEach(g.items) { r in
                        Button { editing = Edit(id: r.id, reminder: r) } label: { ReminderRow(reminder: r) }
                            .rowStyle()
                            .swipeActions(edge: .trailing) {
                                Button("删除", systemImage: "trash", role: .destructive) { store.deleteReminder(r.id) }
                                Button(r.isPaused ? "继续" : "暂停", systemImage: r.isPaused ? "play" : "pause") {
                                    store.updateReminder(r.id, paused: !r.isPaused)
                                }
                                .tint(Palette.textSecondary)
                            }
                    }
                } header: {
                    Text(g.name).font(.footnote).foregroundStyle(Palette.textSecondary)
                }
            }
        }
        .overlay {
            if groups.isEmpty {
                EmptyPage(symbol: "bell", title: "还没有安排", text: "提醒、每天要做的、帮你盯着的，都在这里。", action: "新建一条") {
                    editing = Edit(id: "new")
                }
            }
        }
        .page("即将发生", root: true)
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Button { editing = Edit(id: "new") } label: { Image(systemName: "plus") }.tint(Palette.text).accessibilityLabel("新建提醒")
            }
        }
        .sheet(item: $editing) { ReminderEditor(existing: $0.reminder) }
        .task {
            if store.reminders.contains(where: { !$0.isDone }) { await store.allowNotifications() }
        }
    }
}

private struct ReminderRow: View {
    @Environment(AgentStore.self) private var store
    let reminder: Reminder

    private var symbol: String {
        if reminder.isPaused { return "pause.fill" }
        switch reminder.kind {
        case .time: return "bell.fill"
        case .task: return "sparkles"
        case .watch, .event: return "eye.fill"
        }
    }

    var body: some View {
        HStack(spacing: 12) {
            Group {
                if !reminder.isPaused, let c = store.connector(reminder.connectorId) {
                    ConnectorIcon(icon: c.icon, size: 36)
                } else {
                    Image(systemName: symbol)
                        .font(.system(size: 16))
                        .foregroundStyle(reminder.isPaused ? Palette.textSecondary : Palette.text)
                        .frame(width: 36, height: 36)
                        .background(Palette.bubbleControl, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                }
            }
            .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(reminder.text).font(.body).foregroundStyle(reminder.isPaused ? Palette.textSecondary : Palette.text).multilineTextAlignment(.leading)
                Text((reminder.isPaused ? "暂停了 · " : "") + Fmt.when(reminder)).font(.subheadline).foregroundStyle(Palette.textSecondary)
                if let p = reminder.problem { Text("看不了：\(p)").font(.subheadline).foregroundStyle(Palette.danger) }
            }
            .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            Image(systemName: "chevron.right").font(.footnote.weight(.semibold)).foregroundStyle(Palette.textSecondary).accessibilityHidden(true)
        }
        .contentShape(.rect)
        .accessibilityElement(children: .combine)
    }
}

/// 新建或改一条提醒
struct ReminderEditor: View {
    @Environment(AgentStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    let existing: Reminder?
    @State private var text = ""
    @State private var at = Date.now.addingTimeInterval(3600)
    @State private var repeats: Reminder.Repeat?
    @State private var asksDelete = false

    /// 盯着的事没有固定时间
    private var timed: Bool { existing.map { $0.kind == .time || $0.kind == .task } ?? true }
    private var valid: Bool { !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && (!timed || repeats != nil || at > .now) }

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("内容", text: $text, prompt: Text("要提醒什么").foregroundStyle(Palette.textSecondary), axis: .vertical)
                        .lineLimit(1...5)
                        .tint(Palette.cursor)
                        .rowStyle()
                    if let t = existing?.task {
                        VStack(alignment: .leading, spacing: 2) {
                            Text("到时候它会做").font(.footnote).foregroundStyle(Palette.textSecondary)
                            Text(t).font(.body).foregroundStyle(Palette.text)
                        }
                        .accessibilityElement(children: .combine)
                        .rowStyle()
                    }
                }
                if timed {
                    Section {
                        DatePicker("时间", selection: $at, displayedComponents: [.date, .hourAndMinute])
                            .environment(\.locale, Locale(identifier: "zh_CN"))
                            .rowStyle()
                        Picker("重复", selection: $repeats) {
                            Text("不重复").tag(Reminder.Repeat?.none)
                            ForEach(Reminder.Repeat.allCases, id: \.self) { Text(Fmt.name($0)).tag(Reminder.Repeat?.some($0)) }
                        }
                        .rowStyle()
                    } footer: {
                        if repeats == nil, at <= .now { Text("这个时间已经过了，往后挑一个。").foregroundStyle(Palette.danger) }
                    }
                } else if let r = existing {
                    Section {
                        LabeledContent("什么时候告诉你", value: Fmt.when(r)).rowStyle()
                        LabeledContent("下次检查", value: Fmt.dayAndClock(r.date)).rowStyle()
                    }
                }
                if let r = existing {
                    Section {
                        Button(r.isPaused ? "继续" : "先暂停") {
                            store.updateReminder(r.id, paused: !r.isPaused)
                            dismiss()
                        }
                        .foregroundStyle(Palette.text)
                        .rowStyle()
                        Button("删除", role: .destructive) { asksDelete = true }
                            .foregroundStyle(Palette.danger)
                            .rowStyle()
                            .confirmationDialog("删除这条提醒？", isPresented: $asksDelete, titleVisibility: .visible) {
                                Button("删除", role: .destructive) {
                                    store.deleteReminder(r.id)
                                    dismiss()
                                }
                            }
                    }
                }
            }
            .scrollContentBackground(.hidden)
            .navigationTitle(existing == nil ? "新提醒" : "改提醒")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button { dismiss() } label: { Image(systemName: "xmark") }.tint(Palette.text).accessibilityLabel("关闭")
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Button(action: save) { Text("存好").foregroundStyle(valid ? Palette.userText : Palette.textSecondary) }
                        .buttonStyle(.glassProminent)
                        .tint(Palette.accent)
                        .disabled(!valid)
                }
            }
        }
        .tint(Palette.accentText)
        .presentationDetents([.medium, .large])
        .presentationBackground(Palette.background)
        .onAppear {
            guard let r = existing else { return }
            text = r.text
            at = r.date
            repeats = r.repeat
        }
    }

    private func save() {
        let t = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if let r = existing {
            store.updateReminder(
                r.id, text: t == r.text ? nil : t, at: timed && at != r.date ? at : nil, repeats: timed && repeats != r.repeat ? .some(repeats) : nil)
        } else {
            store.addReminder(text: t, at: at, repeats: repeats)
        }
        Task { await store.allowNotifications() }
        dismiss()
    }
}

/// 空页面：说清以后会有什么，给一个能点的开始
struct EmptyPage: View {
    let symbol: String
    let title: String
    let text: String
    var action: String?
    var run: @MainActor () -> Void = {}

    var body: some View {
        VStack(spacing: 10) {
            Image(systemName: symbol).font(.largeTitle).foregroundStyle(Palette.textSecondary).accessibilityHidden(true)
            Text(title).font(.headline).foregroundStyle(Palette.text)
            Text(text).font(.subheadline).foregroundStyle(Palette.textSecondary).multilineTextAlignment(.center)
            if let action {
                Button(action, action: run).buttonStyle(PillStyle(kind: .strong, wide: false, height: 44)).padding(.top, 8)
            }
        }
        .padding(32)
        .frame(maxWidth: 400)
    }
}
