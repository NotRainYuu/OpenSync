import QuickLook
import SwiftUI

/// 气泡的形状：外侧 24，和同一方相接的角 6
func bubbleShape(mine: Bool, above: Bool, below: Bool) -> UnevenRoundedRectangle {
    let r = Metric.radius, j = Metric.joined
    let top = above ? j : r, bottom = below ? j : r
    return UnevenRoundedRectangle(
        topLeadingRadius: mine ? r : top, bottomLeadingRadius: mine ? r : bottom,
        bottomTrailingRadius: mine ? bottom : r, topTrailingRadius: mine ? top : r, style: .continuous)
}

struct RowView: View, Equatable {
    let row: ChatRow
    let ns: Namespace.ID
    let reply: @MainActor (String, String) -> Void

    nonisolated static func == (a: RowView, b: RowView) -> Bool { a.row == b.row }

    var body: some View {
        VStack(spacing: 0) {
            if let time = row.time {
                Text(time).font(.footnote).foregroundStyle(Palette.textSecondary).padding(.top, 4).padding(.bottom, 12)
            }
            if case let .mine(item) = row.face {
                MyBubble(row: row, item: item, ns: ns)
            } else {
                AgentBubble(row: row, ns: ns, reply: reply)
            }
        }
        .padding(.top, row.gap)
    }
}

// MARK: - 它说的

private struct AgentBubble: View {
    @Environment(\.column) private var column
    @Environment(Shell.self) private var shell
    let row: ChatRow
    let ns: Namespace.ID
    let reply: @MainActor (String, String) -> Void

    private var copyText: String? {
        if case let .text(i) = row.face, !i.body.isEmpty { i.body } else { nil }
    }
    private var itemID: Item.ID? {
        switch row.face {
        case let .text(i), let .card(i, _): i.id
        default: nil
        }
    }

    var body: some View {
        let shape = bubbleShape(mine: false, above: row.above, below: row.below)
        Side(maxWidth: column * Metric.agentWidth) {
            // 里面换内容时（三个点变成字、卡片收成一行）始终是同一个气泡：它自己变大变小，内容交叉淡化
            ZStack(alignment: .topLeading) { content }
                // 流式写字时气泡始终和字一样大：慢慢长的话，新字会被边切掉一半
                .mask { shape }
                .background {
                    shape.fill(Palette.bubble)
                        .overlay { if shell.highlight != nil, shell.highlight == itemID { shape.fill(Palette.text.opacity(0.12)).transition(.opacity) } }
                }
                .contentShape(.contextMenuPreview, shape)
                .contextMenu {
                    if let copyText {
                        Button("复制", systemImage: "doc.on.doc") {
                            UIPasteboard.general.string = copyText
                            announce("已复制")
                        }
                    }
                }
        }
        .accessibilityElement(children: .contain)
    }

    @ViewBuilder private var content: some View {
        switch row.face {
        case let .text(item) where !(item.isStreaming && item.body.isEmpty):
            AgentText(item: item, replies: row.replies, ns: ns, reply: reply).transition(.opacity)
        case let .card(item, card):
            CardView(item: item, card: card).padding(16).transition(.opacity)
        case .setup:
            SetupCard().padding(16).transition(.opacity)
        default:
            TypingDots().transition(.opacity.animation(.easeOut(duration: 0.12)))
        }
    }
}

private struct AgentText: View {
    @Environment(AgentStore.self) private var store
    @Environment(Shell.self) private var shell
    @Environment(\.accessibilityReduceMotion) private var calm
    let item: Item
    let replies: [String]
    let ns: Namespace.ID
    let reply: @MainActor (String, String) -> Void
    /// 这条是看着它写出来的，新字要淡入；写完以后换回普通文字
    @State private var live = false

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if let e = item.event {
                HStack(spacing: 6) {
                    if let c = store.connector(e.connectorId) {
                        ConnectorIcon(icon: c.icon, size: 16)
                    } else {
                        Image(systemName: "bell.fill").font(.caption2).accessibilityHidden(true)
                    }
                    Text(e.label)
                }
                .font(.footnote)
                .foregroundStyle(Palette.textSecondary)
                .padding(.bottom, 8)
            }
            if !item.body.isEmpty {
                MarkdownView(blocks: Markdown.parse(item.body, live: item.isStreaming), live: live || item.isStreaming)
            }
            if let files = item.files, !files.isEmpty {
                FilesView(files: files).padding(.top, item.body.isEmpty ? 0 : 10)
            }
            if let e = item.error { ErrorAction(item: item, error: e).padding(.top, 10) }
            ForEach(Array(replies.enumerated()), id: \.offset) { i, text in
                ReplyRow(text: text, index: i, key: "\(item.id)#\(i)", ns: ns, reply: reply)
                    .padding(.top, i == 0 ? 12 : 8)
                    .transition(
                        calm
                            ? AnyTransition.opacity.animation(Motion.calm)
                            : AnyTransition.asymmetric(
                                insertion: .offset(y: 6).combined(with: .opacity).animation(Motion.arrive.delay(Double(i) * 0.05)),
                                removal: .opacity.animation(.easeOut(duration: 0.18))))
            }
        }
        .padding(.horizontal, 16)
        .padding(.top, 12)
        .padding(.bottom, replies.isEmpty ? 12 : 17)
        .task(id: item.isStreaming) {
            if item.isStreaming {
                live = true
            } else if live {
                try? await Task.sleep(for: .seconds(0.6))
                live = false
            }
        }
    }
}

/// 一条建议回答：整行、左对齐、虚线框。点了以后框和字各自飞去新的气泡
private struct ReplyRow: View {
    let text: String
    let index: Int
    let key: String
    let ns: Namespace.ID
    let reply: @MainActor (String, String) -> Void

    var body: some View {
        Button { reply(text, key) } label: {
            Text(text)
                .font(.subheadline)
                .foregroundStyle(Palette.text)
                .multilineTextAlignment(.leading)
                .fixedSize(horizontal: false, vertical: true)
                .matchedGeometryEffect(id: "text-\(key)", in: ns, properties: .position, anchor: .leading)
                .padding(.horizontal, 10)
                .padding(.vertical, 8)
                .frame(maxWidth: .infinity, minHeight: 38, alignment: .leading)
                .hit(4)
        }
        .buttonStyle(ReplyStyle(key: key, ns: ns))
        .accessibilityHint("点一下就发出去")
        .accessibilityIdentifier("reply.\(index)")
    }

    private struct ReplyStyle: ButtonStyle {
        let key: String
        let ns: Namespace.ID
        func makeBody(configuration: Configuration) -> some View {
            configuration.label.background {
                let box = RoundedRectangle(cornerRadius: 8, style: .continuous)
                ZStack {
                    box.fill(configuration.isPressed ? Palette.bubbleControl : Palette.bubble)
                    box.strokeBorder(Palette.dashed, style: StrokeStyle(lineWidth: 1, dash: [2, 2]))
                }
                .matchedGeometryEffect(id: "box-\(key)", in: ns)
            }
        }
    }
}

/// 三个点依次起伏
struct TypingDots: View {
    @Environment(\.accessibilityReduceMotion) private var calm

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 30, paused: calm)) { t in
            let s = t.date.timeIntervalSinceReferenceDate
            HStack(spacing: 5) {
                ForEach(0..<3, id: \.self) { i in
                    let wave = calm ? 0.5 : max(0, sin(s * 5.2 - Double(i) * 0.9))
                    Circle()
                        .fill(Palette.textSecondary)
                        .frame(width: 8, height: 8)
                        .opacity(0.45 + 0.55 * wave)
                        .offset(y: calm ? 0 : -4 * wave)
                }
            }
        }
        .frame(height: 23.5)
        .padding(.horizontal, 18)
        .padding(.vertical, 12)
        .accessibilityElement()
        .accessibilityLabel("正在输入")
    }
}

private struct ErrorAction: View {
    @Environment(AgentStore.self) private var store
    @Environment(Shell.self) private var shell
    let item: Item
    let error: ItemError

    var body: some View {
        HStack(spacing: 8) {
            Label("没有完成", systemImage: "exclamationmark.circle.fill")
                .font(.footnote)
                .foregroundStyle(Palette.danger)
            Spacer(minLength: 8)
            if error.action == "settings" {
                Button("去设置") { shell.open(.ai) }.buttonStyle(PillStyle(wide: false))
            } else if error.action == "retry" {
                Button("再试一次") { store.retry(item.id) }
                    .buttonStyle(PillStyle(wide: false))
                    .disabled(store.run.isBusy)
            }
        }
    }
}

/// 还没有接 AI：直接在对话里接，或者先看演示
private struct SetupCard: View {
    @Environment(AgentStore.self) private var store
    @Environment(Shell.self) private var shell

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("先接上一个 AI，我才能回话。")
                .bodyText()
                .foregroundStyle(Palette.text)
                .fixedSize(horizontal: false, vertical: true)
            VStack(spacing: 8) {
                Button("接上 AI") { shell.open(.ai) }.buttonStyle(PillStyle(kind: .strong))
                Button("先看演示") { store.setDemo(true) }.buttonStyle(PillStyle())
            }
        }
    }
}

// MARK: - 你说的

private struct MyBubble: View {
    @Environment(\.column) private var column
    @Environment(AgentStore.self) private var store
    let row: ChatRow
    let item: Item
    let ns: Namespace.ID

    private var key: String { row.flight ?? item.id }

    var body: some View {
        let shape = bubbleShape(mine: true, above: row.above, below: row.below)
        Side(trailing: true, maxWidth: column * Metric.userWidth) {
            VStack(alignment: .trailing, spacing: 4) {
                said(shape).opacity(row.delivery == .sent ? 1 : 0.75)
                if row.delivery == .unsent { unsent.transition(.opacity) }
            }
            .animation(Motion.calm, value: row.delivery)
        }
    }

    /// 不调淡：这一行就是要你看见的
    private var unsent: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 16) { unsentButtons }
            VStack(alignment: .trailing, spacing: 16) { unsentButtons }
        }
    }
    @ViewBuilder private var unsentButtons: some View {
        Button { store.resend(item.id) } label: {
            Label("没发出去，点一下重发", systemImage: "exclamationmark.circle.fill")
        }
        .buttonStyle(QuietTextStyle(color: Palette.danger))
        .accessibilityIdentifier("unsent.resend")
        Button("删掉") { store.discard(item.id) }
            .buttonStyle(QuietTextStyle())
            .accessibilityLabel("删掉这条没发出去的")
            .accessibilityIdentifier("unsent.discard")
    }

    private func said(_ shape: UnevenRoundedRectangle) -> some View {
        VStack(alignment: .trailing, spacing: 4) {
            if let files = item.files, !files.isEmpty {
                FilesView(files: files)
            } else if let drafts = store.localFiles[item.id] {
                DraftsView(drafts: drafts)
            }
            if !item.body.isEmpty {
                Text(item.body)
                    .bodyText()
                    .foregroundStyle(Palette.userText)
                    .fixedSize(horizontal: false, vertical: true)
                    .matchedGeometryEffect(id: "text-\(key)", in: ns, properties: .position, anchor: .leading)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 12)
                    .background { shape.fill(Palette.userBubble).matchedGeometryEffect(id: "box-\(key)", in: ns) }
                    .contentShape(.contextMenuPreview, shape)
                    .contextMenu {
                        Button("复制", systemImage: "doc.on.doc") {
                            UIPasteboard.general.string = item.body
                            announce("已复制")
                        }
                    }
                    .accessibilityLabel("你说：\(item.body)")
            }
        }
    }
}

// MARK: - 图片和文件

struct FilesView: View {
    @Environment(Shell.self) private var shell
    let files: [FileRef]

    var body: some View {
        VStack(alignment: .trailing, spacing: 4) {
            ForEach(files) { f in
                if f.isImage {
                    Button { shell.open(.image(f.url)) } label: {
                        RemoteImage(path: f.url) { Palette.bubbleControl }
                            .frame(width: files.count > 1 ? 150 : 220, height: files.count > 1 ? 150 : 220)
                            .clipShape(.rect(cornerRadius: 18, style: .continuous))
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("图片：\(f.name)，点开看大图")
                } else {
                    FileButton(file: f)
                }
            }
        }
    }
}

/// 刚选好发出去、还没传完的
private struct DraftsView: View {
    let drafts: [AgentStore.Draft]
    var body: some View {
        VStack(alignment: .trailing, spacing: 4) {
            ForEach(drafts) { d in
                if d.isImage, let image = UIImage(data: d.data) {
                    Image(uiImage: image).resizable().scaledToFill()
                        .frame(width: drafts.count > 1 ? 150 : 220, height: drafts.count > 1 ? 150 : 220)
                        .clipShape(.rect(cornerRadius: 18, style: .continuous))
                        .accessibilityLabel("图片：\(d.name)")
                } else {
                    FileChip(name: d.name, note: Fmt.bytes(d.data.count))
                }
            }
        }
    }
}

/// 点开用系统的预览看，也能从那里存走、发给别人
private struct FileButton: View {
    @Environment(AgentStore.self) private var store
    let file: FileRef
    @State private var busy = false
    @State private var shown: URL?

    var body: some View {
        Button {
            busy = true
            Task {
                shown = await store.download(file)
                busy = false
            }
        } label: {
            FileChip(name: file.name, note: busy ? "正在打开" : Fmt.bytes(file.size))
        }
        .buttonStyle(.plain)
        .disabled(busy)
        .quickLookPreview($shown)
        .accessibilityHint("点开看")
    }
}

struct FileChip: View {
    let name: String
    let note: String
    var body: some View {
        HStack(spacing: 10) {
            Image(systemName: "doc.fill").font(.title3).foregroundStyle(Palette.textSecondary)
            VStack(alignment: .leading, spacing: 2) {
                Text(name).font(.subheadline).foregroundStyle(Palette.text).lineLimit(2).truncationMode(.middle)
                Text(note).font(.footnote).foregroundStyle(Palette.textSecondary)
            }
        }
        .padding(12)
        .background(Palette.bubble, in: RoundedRectangle(cornerRadius: 18, style: .continuous))
        .accessibilityElement(children: .combine)
    }
}
