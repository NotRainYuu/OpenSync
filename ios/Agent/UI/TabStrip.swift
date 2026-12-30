import SwiftUI

/// 底部浮着的标签栏：对话、连接器、即将发生、活动、记忆。是一整条玻璃胶囊，只有图标，
/// 选中的那个底下有一块浅一点的胶囊，换的时候滑过去
struct TabStrip: View {
    @Environment(AgentStore.self) private var store
    @Environment(Shell.self) private var shell
    @Namespace private var ns
    /// 横屏时矮一些
    let low: Bool

    // 照截图：高 61，离屏幕底边 21，和输入框隔 11
    private static func tall(_ low: Bool) -> CGFloat { low ? 46 : 61 }
    static func lift(_ low: Bool) -> CGFloat { low ? 12 : 21 }

    /// 内容离安全区底边要让出多少。home 是底边安全区的高度，标签栏有一截在它里面
    static func room(home: CGFloat, low: Bool) -> CGFloat { max(2, lift(low) + tall(low) + (low ? 8 : 11) - home) }

    var body: some View {
        HStack(spacing: 0) {
            tab(nil, "对话", "message", dot: false)
            ForEach(Shell.Page.tabs) { p in
                tab(p, p.title, p.symbol, dot: p == .connectors && store.needsAttention)
            }
        }
        .padding(4)
        .frame(maxWidth: 440)
        .frame(height: Self.tall(low))
        .floating(Capsule(), solid: Palette.glassButton, interactive: false)
        .padding(.horizontal, 21)
        .accessibilityElement(children: .contain)
        .accessibilityAddTraits(.isTabBar)
        .sensoryFeedback(.selection, trigger: shell.tab)
    }

    private func tab(_ p: Shell.Page?, _ title: String, _ symbol: String, dot: Bool) -> some View {
        let on = shell.tab == p
        return Button { shell.go(p) } label: {
            Image(systemName: symbol)
                .font(.system(size: 21))
                .foregroundStyle(Palette.text)
                .overlay(alignment: .topTrailing) {
                    if dot { Circle().fill(Palette.unread).frame(width: 8, height: 8).offset(x: 6, y: -4) }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background {
                    if on { Capsule().fill(Palette.text.opacity(0.14)).matchedGeometryEffect(id: "on", in: ns) }
                }
                .contentShape(.capsule)
        }
        .buttonStyle(TabStyle())
        .accessibilityLabel(dot ? "\(title)，有服务要重新连" : title)
        .accessibilityAddTraits(on ? .isSelected : [])
        .accessibilityShowsLargeContentViewer { Label(title, systemImage: symbol) }
        .accessibilityIdentifier("tab.\(p?.rawValue ?? "chat")")
    }

    private struct TabStyle: ButtonStyle {
        func makeBody(configuration: Configuration) -> some View {
            configuration.label.opacity(configuration.isPressed ? 0.55 : 1).animation(Motion.tap, value: configuration.isPressed)
        }
    }
}
