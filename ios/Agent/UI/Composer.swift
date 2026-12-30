import AVFoundation
import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

/// 输入框和它上面的一行小字（演示模式、断线）
struct ComposerArea: View {
    @Environment(AgentStore.self) private var store
    @Environment(Shell.self) private var shell
    @Environment(\.dock) private var dock
    let send: @MainActor (String, [AgentStore.Draft]) -> Void
    let onFocus: @MainActor (Bool) -> Void

    @State private var text = ""
    @State private var files: [AgentStore.Draft] = []
    @State private var dictation = Dictation()
    /// 开始说话之前已经打好的字
    @State private var typed = ""
    @State private var hearing = false
    @State private var picksPhotos = false
    @State private var picksFiles = false
    @State private var takesPhoto = false
    @State private var photos: [PhotosPickerItem] = []
    @FocusState private var focused: Bool
    /// 切到别的页时要留多高的位置
    @State private var tall: CGFloat = 44
    /// 一行字有多高。字很大时两边的图标跟着居中
    @ScaledMetric(relativeTo: .body) private var lineHeight: CGFloat = 22
    private var rowHeight: CGFloat { max(44, lineHeight + 20) }

    private enum Act { case mic, send, stop, done }
    private var act: Act {
        if dictation.isRunning { return .done }
        if !files.isEmpty || !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { return .send }
        return store.run.isBusy ? .stop : .mic
    }

    var body: some View {
        ZStack(alignment: .bottom) {
            // 切到标签栏上别的页时拿掉，只留位置；打了一半的字和附件都还在
            if shell.tab == nil {
                VStack(spacing: 8) {
                    strip
                    GlassEffectContainer { bar }
                }
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { tall = $0 }
            } else {
                Color.clear.frame(height: tall)
            }
        }
        .padding(.horizontal, Metric.edge)
        .padding(.top, 8)
        // 下面是标签栏，键盘上来以后是键盘
        .padding(.bottom, dock)
        .frame(maxWidth: Metric.column + Metric.edge * 2)
        .frame(maxWidth: .infinity)
        .animation(Motion.send, value: act)
        .animation(Motion.morph, value: files.map(\.id))
        .animation(Motion.morph, value: store.lost)
        .onChange(of: focused) { _, on in onFocus(on) }
        // 换页了：键盘收起来，不然标签栏一直让着；话筒也停，听到的字留着
        .onChange(of: shell.tab) { _, tab in
            guard tab != nil else { return }
            focused = false
            if dictation.isRunning { tap() }
        }
        .onChange(of: dictation.text) { _, heard in
            if hearing, !heard.isEmpty { text = typed + heard }
        }
        .onChange(of: dictation.problem) { _, p in
            if let p { store.toast = .init(text: p, isError: true) }
        }
        // 服务器不收的放回来让你改。这时候可能已经在打下一句了，两句都留着
        .onChange(of: store.returned) { _, m in
            guard let m else { return }
            store.returned = nil
            text = [m.text, text].filter { !$0.isEmpty }.joined(separator: "\n")
            files = m.files + files
        }
        .sensoryFeedback(.impact(weight: .medium), trigger: dictation.isRunning)
        .photosPicker(isPresented: $picksPhotos, selection: $photos, maxSelectionCount: max(1, Self.most - files.count), matching: .images)
        .onChange(of: photos) { _, picked in
            guard !picked.isEmpty else { return }
            photos = []
            Task { await add(picked) }
        }
        .fileImporter(isPresented: $picksFiles, allowedContentTypes: [.item], allowsMultipleSelection: true) { r in
            if case let .success(urls) = r { Task { await add(urls) } }
        }
        .fullScreenCover(isPresented: $takesPhoto) {
            CameraPicker { image in add(image, name: "照片.jpg") }.ignoresSafeArea()
        }
        .onDisappear { dictation.stop() }
    }

    // MARK: 输入框

    private var bar: some View {
        VStack(alignment: .leading, spacing: 0) {
            if !files.isEmpty { thumbnails.transition(.opacity) }
            HStack(alignment: .bottom, spacing: 0) {
                leading
                ZStack(alignment: .leading) {
                    if dictation.isRunning {
                        VStack(alignment: .leading, spacing: 4) {
                            if !text.isEmpty { Text(text).font(.body).foregroundStyle(Palette.text).lineLimit(5).truncationMode(.head) }
                            Waveform(dictation: dictation)
                        }
                        .transition(.opacity)
                    } else {
                        TextField("发消息", text: $text, prompt: Text("发消息").foregroundStyle(Palette.placeholder), axis: .vertical)
                            .font(.body)
                            .foregroundStyle(Palette.text)
                            .tint(Palette.cursor)
                            .lineLimit(1...6)
                            .focused($focused)
                            .accessibilityIdentifier("composer.field")
                            .transition(.opacity)
                    }
                }
                .padding(.leading, 2)
                .padding(.vertical, 10)
                .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                trailing
            }
        }
        .contentShape(.rect)
        .onTapGesture { if !dictation.isRunning { focused = true } }
        .floating(RoundedRectangle(cornerRadius: 22, style: .continuous), solid: Palette.composer, interactive: false)
    }

    @ViewBuilder private var leading: some View {
        if dictation.isRunning {
            Button {
                hearing = false
                dictation.stop()
                text = typed
            } label: {
                Image(systemName: "xmark").font(.system(size: 17)).frame(width: 44, height: rowHeight).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .foregroundStyle(Palette.text)
            .accessibilityLabel("取消语音输入")
        } else {
            Menu {
                Button("照片", systemImage: "photo.on.rectangle") { picksPhotos = true }
                if UIImagePickerController.isSourceTypeAvailable(.camera) {
                    Button("拍照", systemImage: "camera") { takesPhoto = true }
                }
                Button("文件", systemImage: "folder") { picksFiles = true }
            } label: {
                Image(systemName: "plus").font(.system(size: 19)).frame(width: 44, height: rowHeight).contentShape(.rect)
            }
            .menuOrder(.fixed)
            .buttonStyle(.plain)
            .tint(Palette.text)
            .foregroundStyle(Palette.text)
            .accessibilityLabel("添加照片或文件")
            .accessibilityIdentifier("composer.plus")
        }
    }

    /// 话筒、发送、停止、说完了是同一个按钮，图标互相变形
    private var trailing: some View {
        let filled = act != .mic
        return Button(action: tap) {
            ZStack {
                Circle()
                    .fill(act == .stop ? Palette.bubbleControl : Palette.accent)
                    .frame(width: 32, height: 32)
                    .scaleEffect(filled ? 1 : 0.4)
                    .opacity(filled ? 1 : 0)
                Image(systemName: symbol)
                    .font(.system(size: act == .mic ? 19 : act == .stop ? 13 : 16, weight: act == .mic ? .regular : .bold))
                    .foregroundStyle(act == .mic || act == .stop ? Palette.text : Palette.userText)
                    .contentTransition(.symbolEffect(.replace))
            }
            .frame(width: 44, height: rowHeight)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
        .accessibilityIdentifier(identifier)
    }

    private var symbol: String {
        switch act {
        case .mic: "mic"
        case .send: "arrow.up"
        case .stop: "stop.fill"
        case .done: "checkmark"
        }
    }
    private var label: String {
        switch act {
        case .mic: "语音输入"
        case .send: "发送"
        case .stop: "停下"
        case .done: "说完了"
        }
    }
    private var identifier: String {
        switch act {
        case .mic, .done: "composer.mic"
        case .send: "composer.send"
        case .stop: "composer.stop"
        }
    }

    private func tap() {
        switch act {
        case .mic:
            typed = text
            hearing = true
            Task {
                await dictation.start()
                // 问能不能用话筒的时候换了页
                if shell.tab != nil { dictation.stop() }
            }
        case .done:
            dictation.stop()
            // 停下以后还会来最后一次修正，等一下再放开给你改
            Task {
                try? await Task.sleep(for: .seconds(1))
                if !dictation.isRunning { hearing = false }
            }
        case .stop:
            store.stopRun()
        case .send:
            hearing = false
            let message = text, attached = files
            text = ""
            files = []
            send(message, attached)
        }
    }

    // MARK: 附件

    private var thumbnails: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 8) {
                ForEach(files) { f in
                    Group {
                        if f.isImage, let image = UIImage(data: f.data) {
                            Image(uiImage: image).resizable().scaledToFill()
                        } else {
                            VStack(spacing: 4) {
                                Image(systemName: "doc.fill").font(.title3).foregroundStyle(Palette.textSecondary)
                                Text(f.name).font(.caption2).foregroundStyle(Palette.text).lineLimit(2).multilineTextAlignment(.center)
                            }
                            .padding(6)
                            .frame(maxWidth: .infinity, maxHeight: .infinity)
                            .background(Palette.bubbleControl)
                        }
                    }
                    .frame(width: 72, height: 72)
                    .clipShape(.rect(cornerRadius: 14, style: .continuous))
                    .accessibilityLabel(f.name)
                    .overlay(alignment: .topTrailing) {
                        Button { files.removeAll { $0.id == f.id } } label: {
                            Image(systemName: "xmark")
                                .font(.system(size: 9, weight: .bold))
                                .foregroundStyle(Palette.background)
                                .frame(width: 20, height: 20)
                                .background(Palette.text, in: .circle)
                                .padding(4)
                                .frame(width: 44, height: 44, alignment: .topTrailing)
                                .contentShape(.rect)
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("去掉 \(f.name)")
                    }
                    .transition(.scale(scale: 0.8).combined(with: .opacity))
                }
            }
            .padding(.horizontal, 10)
            .padding(.top, 10)
        }
        .scrollIndicators(.hidden)
        .dynamicTypeSize(...DynamicTypeSize.xLarge)
    }

    /// 服务器一次最多收 20 MB、10 个
    nonisolated private static let limit = 20_000_000
    private static let most = 10

    private func attach(_ d: AgentStore.Draft) {
        guard files.count < Self.most else {
            store.toast = .init(text: "一次最多带 \(Self.most) 个，剩下的下一条再发。", isError: true)
            return
        }
        files.append(d)
    }

    private func add(_ picked: [PhotosPickerItem]) async {
        for (n, p) in picked.enumerated() {
            guard let d = try? await p.loadTransferable(type: Data.self), let image = UIImage(data: d) else {
                store.toast = .init(text: "有一张照片打不开，换一张试试。", isError: true)
                continue
            }
            add(image, name: "照片 \(n + 1).jpg")
        }
    }

    /// 缩到长边 2048 再转成 JPEG：看得清，传得快，哪家 AI 都认
    private func add(_ image: UIImage, name: String) {
        let k = min(1, 2048 / max(image.size.width * image.scale, image.size.height * image.scale, 1))
        let size = CGSize(width: image.size.width * image.scale * k, height: image.size.height * image.scale * k)
        let f = UIGraphicsImageRendererFormat()
        f.scale = 1
        let data = UIGraphicsImageRenderer(size: size, format: f).jpegData(withCompressionQuality: 0.85) { _ in
            image.draw(in: CGRect(origin: .zero, size: size))
        }
        attach(.init(name: name, mime: "image/jpeg", data: data))
    }

    /// 先看大小再读，也不占着界面：选了个两三 GB 的视频，不能卡在那里
    nonisolated private static func read(_ url: URL) async -> (data: Data?, problem: String) {
        let open = url.startAccessingSecurityScopedResource()
        defer { if open { url.stopAccessingSecurityScopedResource() } }
        let size = (try? url.resourceValues(forKeys: [.fileSizeKey]))?.fileSize ?? 0
        guard size <= limit else { return (nil, "「\(url.lastPathComponent)」太大了，最多 20 MB。") }
        guard let d = try? Data(contentsOf: url) else { return (nil, "打不开「\(url.lastPathComponent)」。") }
        guard d.count <= limit else { return (nil, "「\(url.lastPathComponent)」太大了，最多 20 MB。") }
        return d.isEmpty ? (nil, "「\(url.lastPathComponent)」是空的。") : (d, "")
    }

    private func add(_ urls: [URL]) async {
        for url in urls {
            let got = await Task.detached { await Self.read(url) }.value
            guard let d = got.data else {
                store.toast = .init(text: got.problem, isError: true)
                continue
            }
            let type = UTType(filenameExtension: url.pathExtension)
            if type?.conforms(to: .image) == true, let image = UIImage(data: d) {
                add(image, name: url.deletingPathExtension().lastPathComponent + ".jpg")
            } else {
                attach(.init(name: url.lastPathComponent, mime: type?.preferredMIMEType ?? "application/octet-stream", data: d))
            }
        }
    }

    // MARK: 上面那行小字

    @ViewBuilder private var strip: some View {
        if store.lost {
            line("没连上服务器，正在重试", symbol: "wifi.slash", action: "现在重试") {
                store.stop()
                store.start()
            }
        } else if store.demo {
            line("演示模式，没有接真的 AI", symbol: nil, action: "接上 AI") { shell.open(.ai) }
        }
    }

    private func line(_ text: String, symbol: String?, action: String, _ run: @escaping @MainActor () -> Void) -> some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 10) { lineContent(text, symbol, action, run) }
            VStack(spacing: 0) { lineContent(text, symbol, action, run) }
        }
        .font(.footnote)
        // 一直占着位置的一行小字，字号到一定大小就不再变大，免得把对话挤没了
        .dynamicTypeSize(...DynamicTypeSize.accessibility1)
        .frame(maxWidth: .infinity)
        .transition(.opacity)
    }

    @ViewBuilder private func lineContent(_ text: String, _ symbol: String?, _ action: String, _ run: @escaping @MainActor () -> Void) -> some View {
        HStack(spacing: 5) {
            if let symbol { Image(systemName: symbol).accessibilityHidden(true) }
            Text(text)
        }
        .foregroundStyle(Palette.textSecondary)
        Button(action, action: run).buttonStyle(QuietTextStyle(color: Palette.accentText))
    }
}

/// 说话时的音量波形：新的从右边进来
private struct Waveform: View {
    let dictation: Dictation
    @State private var levels = [Double](repeating: 0, count: 60)

    var body: some View {
        Canvas { ctx, size in
            let step: CGFloat = 5
            let n = min(levels.count, Int(size.width / step))
            for i in 0..<n {
                let h = 3 + (size.height - 3) * levels[levels.count - 1 - i]
                let r = CGRect(x: size.width - CGFloat(i + 1) * step, y: (size.height - h) / 2, width: 2.5, height: h)
                ctx.fill(Path(roundedRect: r, cornerRadius: 1.25), with: .color(Palette.accentText))
            }
        }
        .frame(height: 24)
        .task {
            while !Task.isCancelled {
                levels.removeFirst()
                levels.append(dictation.level)
                try? await Task.sleep(for: .milliseconds(55))
            }
        }
        .accessibilityElement()
        .accessibilityLabel("正在听你说")
    }
}

/// 系统相机
private struct CameraPicker: UIViewControllerRepresentable {
    @Environment(\.dismiss) private var dismiss
    let done: @MainActor (UIImage) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(self) }
    func makeUIViewController(context: Context) -> UIImagePickerController {
        let c = UIImagePickerController()
        c.sourceType = .camera
        c.delegate = context.coordinator
        return c
    }
    func updateUIViewController(_ c: UIImagePickerController, context: Context) {}

    @MainActor final class Coordinator: NSObject, UIImagePickerControllerDelegate, UINavigationControllerDelegate {
        let parent: CameraPicker
        init(_ p: CameraPicker) { parent = p }
        func imagePickerController(_ c: UIImagePickerController, didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]) {
            if let image = info[.originalImage] as? UIImage { parent.done(image) }
            parent.dismiss()
        }
        func imagePickerControllerDidCancel(_ c: UIImagePickerController) { parent.dismiss() }
    }
}
