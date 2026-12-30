import AVFoundation
import SwiftUI
import Vision
import VisionKit

/// 第一次打开，或者换一台服务器：填地址和 6 位配对码，或者扫码
struct PairView: View {
    @Environment(AgentStore.self) private var store
    @Environment(Shell.self) private var shell
    var link: Shell.PairLink?
    /// 已经连着一台，这次是换
    var replacing = false

    @State private var address = ""
    @State private var code = ""
    @State private var busy = false
    @State private var problem: String?
    @State private var scanning = false
    @FocusState private var field: Field?

    private enum Field { case address, code }
    private var ready: Bool { !address.trimmingCharacters(in: .whitespaces).isEmpty && code.count == 6 }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                VStack(alignment: .leading, spacing: 10) {
                    AvatarView(size: 67).padding(.bottom, 6)
                    Text("连上你的服务器").font(.title2.weight(.bold)).foregroundStyle(Palette.text).accessibilityAddTraits(.isHeader)
                    Text(replacing ? "对话都留在原来那台上。" : "在服务器那边打开配对页，就能看到地址和配对码。")
                        .font(.body).foregroundStyle(Palette.textSecondary)
                }
                .fixedSize(horizontal: false, vertical: true)

                if store.removed {
                    ProblemLine(text: "这台手机的配对被取消了，重新配对吧。")
                        .onAppear { announce("这台手机的配对被取消了") }
                        .accessibilityIdentifier("pair.removed")
                }

                if DataScannerViewController.isSupported {
                    Button(action: scan) { Label("扫配对码", systemImage: "qrcode.viewfinder") }
                        .buttonStyle(PillStyle(height: 50))
                        .accessibilityIdentifier("pair.scan")
                }

                InputField(title: "服务器地址", hint: "192.168.1.5:8787", identifier: "pair.address", text: $address)
                    .keyboardType(.URL)
                    .textContentType(.URL)
                    .submitLabel(.next)
                    .focused($field, equals: .address)
                    .onSubmit { field = code.count == 6 ? nil : .code }
                InputField(title: "配对码", hint: "6 位数字", identifier: "pair.code", text: $code)
                    .keyboardType(.numberPad)
                    .textContentType(.oneTimeCode)
                    .monospacedDigit()
                    .focused($field, equals: .code)

                if let problem { ProblemLine(text: problem) }

                Button(action: go) {
                    HStack(spacing: 8) {
                        if busy { ProgressView().controlSize(.small).tint(Palette.userText) }
                        Text(busy ? "正在连接" : "连接")
                    }
                }
                .buttonStyle(PillStyle(kind: .strong, height: 50))
                .disabled(!ready || busy)
                .accessibilityIdentifier("pair.go")
            }
            .padding(.horizontal, 24)
            .padding(.vertical, 32)
            .frame(maxWidth: 480)
            .frame(maxWidth: .infinity)
        }
        .scrollDismissesKeyboard(.interactively)
        .scrollBounceBehavior(.basedOnSize)
        .modifier(PairChrome(on: replacing))
        .animation(Motion.morph, value: problem)
        .sensoryFeedback(trigger: problem) { _, p in p == nil ? nil : .error }
        .onChange(of: code) { _, c in
            let digits = String(c.filter(\.isNumber).prefix(6))
            if digits != c {
                code = digits
            } else if digits.count == 6, field == .code {
                // 数字键盘没有「完成」：填满就收起来，露出「连接」；地址还空着就跳过去
                field = address.trimmingCharacters(in: .whitespaces).isEmpty ? .address : nil
            }
        }
        .onChange(of: shell.pairLink, initial: true) { _, l in fill(link ?? l) }
        .fullScreenCover(isPresented: $scanning) {
            ScannerPage { l in
                scanning = false
                fill(l)
                go()
            }
        }
    }

    private func fill(_ l: Shell.PairLink) {
        if !l.address.isEmpty { address = l.address }
        if !l.code.isEmpty { code = l.code }
    }

    private func scan() {
        Task {
            guard await AVCaptureDevice.requestAccess(for: .video), DataScannerViewController.isAvailable else {
                problem = "没有相机权限。去「设置」里打开，或者手动填。"
                return
            }
            problem = nil
            scanning = true
        }
    }

    private func go() {
        guard ready, !busy else { return }
        field = nil
        busy = true
        problem = nil
        Task {
            // 换服务器时先停掉旧的，不然还会接着连原来那台
            store.stop()
            do {
                try await store.pair(address: address, code: code)
                shell.pairLink = .init()
                if replacing { shell.sheet = nil }
                announce("连上了")
            } catch {
                problem = error.localizedDescription
                store.start()
            }
            busy = false
        }
    }
}

private struct PairChrome: ViewModifier {
    var on: Bool
    func body(content: Content) -> some View {
        if on { content.page("换服务器") } else { content.background(Palette.background) }
    }
}

// MARK: - 扫码

private struct ScannerPage: View {
    @Environment(\.dismiss) private var dismiss
    let found: @MainActor (Shell.PairLink) -> Void
    @State private var wrong = false

    var body: some View {
        ZStack {
            Scanner { text in
                if let l = API.parsePairLink(text) {
                    found(.init(address: l.url, code: l.code))
                } else {
                    wrong = true
                }
            }
            .ignoresSafeArea()
            VStack {
                HStack {
                    Spacer()
                    Button { dismiss() } label: { Image(systemName: "xmark").font(.body.weight(.medium)).frame(width: 44, height: 44) }
                        .buttonStyle(.plain)
                        .foregroundStyle(Palette.text)
                        .floating(Circle(), solid: Palette.glassButton)
                        .accessibilityLabel("关闭")
                }
                Spacer()
                Text(wrong ? "这个码不是配对码，换一个试试。" : "对准服务器配对页上的二维码")
                    .font(.subheadline)
                    .foregroundStyle(Palette.text)
                    .padding(.horizontal, 18)
                    .padding(.vertical, 12)
                    .floating(Capsule(), solid: Palette.namePill, interactive: false)
            }
            .padding(20)
        }
        .sensoryFeedback(.error, trigger: wrong) { _, now in now }
    }
}

private struct Scanner: UIViewControllerRepresentable {
    let read: @MainActor (String) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(read) }

    func makeUIViewController(context: Context) -> DataScannerViewController {
        let c = DataScannerViewController(recognizedDataTypes: [.barcode(symbologies: [.qr])], qualityLevel: .balanced, isHighlightingEnabled: true)
        c.delegate = context.coordinator
        return c
    }

    func updateUIViewController(_ c: DataScannerViewController, context: Context) {
        context.coordinator.read = read
        if !c.isScanning { try? c.startScanning() }
    }

    static func dismantleUIViewController(_ c: DataScannerViewController, coordinator: Coordinator) { c.stopScanning() }

    @MainActor final class Coordinator: NSObject, DataScannerViewControllerDelegate {
        var read: @MainActor (String) -> Void
        private var last = ""
        init(_ r: @escaping @MainActor (String) -> Void) { read = r }

        func dataScanner(_ s: DataScannerViewController, didAdd items: [RecognizedItem], allItems: [RecognizedItem]) {
            for case let .barcode(b) in items {
                guard let text = b.payloadStringValue, text != last else { continue }
                last = text
                read(text)
            }
        }
    }
}
