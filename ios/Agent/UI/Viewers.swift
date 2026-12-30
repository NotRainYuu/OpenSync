import SafariServices
import SwiftUI

/// 在 App 里打开网页
struct SafariView: UIViewControllerRepresentable {
    let url: URL
    func makeUIViewController(context: Context) -> SFSafariViewController {
        SFSafariViewController(url: url)
    }
    func updateUIViewController(_ c: SFSafariViewController, context: Context) {}
}

/// 看大图：双指放大，双击还原
struct ImageViewer: View {
    @Environment(AgentStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    let path: String
    @State private var image: UIImage?
    @State private var failed = false
    @State private var scale: CGFloat = 1
    @State private var offset: CGSize = .zero
    @GestureState private var pinch: CGFloat = 1
    @GestureState private var drag: CGSize = .zero

    var body: some View {
        NavigationStack {
            ZStack {
                Palette.background.ignoresSafeArea()
                if let image {
                    Image(uiImage: image)
                        .resizable()
                        .scaledToFit()
                        .scaleEffect(scale * pinch)
                        .offset(x: offset.width + drag.width, y: offset.height + drag.height)
                        .gesture(
                            MagnifyGesture()
                                .updating($pinch) { v, s, _ in s = v.magnification }
                                .onEnded { v in
                                    withAnimation(Motion.tap) {
                                        scale = min(max(scale * v.magnification, 1), 5)
                                        if scale == 1 { offset = .zero }
                                    }
                                }
                        )
                        .simultaneousGesture(
                            DragGesture()
                                .updating($drag) { v, s, _ in if scale > 1 { s = v.translation } }
                                .onEnded { v in
                                    if scale > 1 { offset = CGSize(width: offset.width + v.translation.width, height: offset.height + v.translation.height) }
                                },
                            isEnabled: scale > 1
                        )
                        .onTapGesture(count: 2) {
                            withAnimation(Motion.morph) {
                                scale = scale > 1 ? 1 : 2.5
                                offset = .zero
                            }
                        }
                        .accessibilityLabel("图片")
                } else if failed {
                    Text("图片打不开了。").font(.subheadline).foregroundStyle(Palette.textSecondary).padding(32)
                } else {
                    ProgressView()
                }
            }
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button { dismiss() } label: { Image(systemName: "xmark") }
                        .accessibilityLabel("关闭")
                        .accessibilityIdentifier("page.close")
                }
            }
            .tint(Palette.text)
        }
        .presentationBackground(Palette.background)
        .task {
            image = await store.loadImage(path)
            failed = image == nil
        }
    }
}
