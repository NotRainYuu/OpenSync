import SwiftUI

/// 顶部中间的头像和名字、右边的「连接」。放进列表的顶栏里，系统才会把滚到下面的内容虚化。
/// 照截图，圆和胶囊的上沿在安全区顶上，左右离边 20
struct TopBar: View {
    @Environment(AgentStore.self) private var store
    @Environment(Shell.self) private var shell
    @Environment(\.verticalSizeClass) private var height

    /// 横屏时高度不够，头像缩小
    private var avatar: CGFloat { height == .compact ? 44 : 67 }

    var body: some View {
        ZStack(alignment: .top) {
            // 切到标签栏上别的页时整个拿掉，只留位置。光是藏起来不够，读屏还会念到
            if shell.tab == nil {
                content
            } else {
                Color.clear.frame(height: shell.headerHeight - Self.gap(height))
            }
        }
        .padding(.horizontal, 20)
        .padding(.top, Self.gap(height))
        // 和系统的顶栏一样，字号到一定大小就不再变大；长按能看大字
        .dynamicTypeSize(...DynamicTypeSize.accessibility1)
        .animation(Motion.menu, value: shell.menu)
    }

    @ViewBuilder private var content: some View {
        GlassEffectContainer(spacing: 6) {
            ZStack(alignment: .top) {
                VStack(spacing: 0) {
                    Color.clear.frame(width: 1, height: avatar - 5)
                    if !shell.menu { NamePill(top: avatar - 5).glassEffectTransition(.materialize) }
                }
                // 菜单打开时名字收起来，但位置留着，不然下面的对话会跟着动
                .frame(minHeight: shell.menu ? shell.headerHeight - TopBar.gap(height) : nil, alignment: .top)
                ConnectButton().frame(maxWidth: .infinity, alignment: .trailing)
            }
        }
        // 截图里头像压着胶囊的上边
        AvatarView(size: avatar, thinking: store.run.isBusy)
            .contentShape(.circle)
            .onTapGesture { shell.open(.persona) }
            .opacity(shell.menu ? 0 : 1)
            .scaleEffect(shell.menu ? 0.9 : 1)
            .animation(Motion.calm, value: store.run.isBusy)
    }

    /// 横屏时顶上没有安全区，自己留一点
    static func gap(_ height: UserInterfaceSizeClass?) -> CGFloat { height == .compact ? 12 : 0 }
}

/// 左上角的菜单。单独一层，打开时盖在对话和顶栏上面
struct MenuButton: View {
    @Environment(Shell.self) private var shell
    @Environment(\.verticalSizeClass) private var height
    @Namespace private var glass

    var body: some View {
        GlassEffectContainer { MenuMorph(ns: glass) }
            .padding(.horizontal, 20)
            .padding(.top, TopBar.gap(height))
            .frame(maxWidth: .infinity, alignment: .leading)
            .dynamicTypeSize(...DynamicTypeSize.accessibility1)
            .sensoryFeedback(.impact(weight: .light), trigger: shell.menu)
    }
}

private struct ConnectButton: View {
    @Environment(AgentStore.self) private var store
    @Environment(Shell.self) private var shell

    var body: some View {
        Button { shell.open(.page(.connectors)) } label: {
            Text("连接")
                .font(.body)
                .foregroundStyle(Palette.text)
                .padding(.horizontal, 16)
                .frame(minWidth: 66, minHeight: 44)
                .floating(Capsule(), solid: Palette.glassButton)
                .overlay(alignment: .topTrailing) {
                    if store.needsAttention {
                        Circle().fill(Palette.unread).frame(width: 8, height: 8).offset(x: -2, y: 1).transition(.scale.combined(with: .opacity))
                    }
                }
        }
        .buttonStyle(.plain)
        .animation(Motion.morph, value: store.needsAttention)
        .accessibilityLabel(store.needsAttention ? "连接，有服务要重新连" : "连接")
        .accessibilityShowsLargeContentViewer()
        .accessibilityIdentifier("header.connect")
    }
}

// MARK: - 名字和状态

private struct NamePill: View {
    @Environment(AgentStore.self) private var store
    @Environment(Shell.self) private var shell
    @Environment(\.verticalSizeClass) private var height
    /// 离顶栏上沿多远
    let top: CGFloat

    private var status: String? {
        if store.run.state != .idle, let l = store.run.label, !l.isEmpty { return l }
        guard store.ready else { return nil }
        return store.lost ? "没连上服务器" : store.link == .connecting ? "正在连接" : nil
    }

    var body: some View {
        Button { shell.open(.persona) } label: {
            ZStack {
                if let status {
                    Shimmer(text: status).id(status).transition(.blurReplace)
                } else {
                    Text(store.displayName).foregroundStyle(Palette.text).transition(.blurReplace)
                }
            }
            .font(.subheadline.weight(.medium))
            .multilineTextAlignment(.center)
            .padding(.horizontal, 12)
            .padding(.top, 9)
            .padding(.bottom, 8)
            .frame(minHeight: 36)
            .floating(Capsule(), solid: Palette.namePill)
            .hit(4)
        }
        .buttonStyle(.plain)
        .animation(Motion.morph, value: status)
        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { shell.headerHeight = top + $0 + TopBar.gap(height) }
        .accessibilityLabel(status.map { "\(store.displayName)，\($0)" } ?? store.displayName)
        .accessibilityHint("改名字、头像和说话方式")
        .accessibilityShowsLargeContentViewer()
        .accessibilityIdentifier("header.name")
        .onChange(of: status) { _, now in
            if let now { announce(now) }
        }
    }
}

/// 文字上有一道光慢慢扫过
struct Shimmer: View {
    @Environment(\.accessibilityReduceMotion) private var calm
    let text: String
    @State private var on = false

    var body: some View {
        if calm {
            Text(text).foregroundStyle(Palette.text)
        } else {
            Text(text)
                .foregroundStyle(Palette.textSecondary)
                .overlay {
                    Text(text)
                        .foregroundStyle(Palette.text)
                        .mask {
                            GeometryReader { g in
                                LinearGradient(colors: [.clear, .black, .clear], startPoint: .leading, endPoint: .trailing)
                                    .frame(width: 70)
                                    .offset(x: on ? g.size.width + 20 : -90)
                            }
                        }
                        .accessibilityHidden(true)
                }
                .onAppear {
                    withAnimation(.linear(duration: 2.2).repeatForever(autoreverses: false)) { on = true }
                }
        }
    }
}

// MARK: - 菜单

/// 同一块玻璃：关着是 44 的圆，打开时自己长成面板，两条横线变成叉
private struct MenuMorph: View {
    @Environment(AgentStore.self) private var store
    @Environment(Shell.self) private var shell
    @Environment(\.roomHeight) private var room
    @Environment(\.column) private var column
    @Environment(\.dynamicTypeSize) private var type
    let ns: Namespace.ID
    @State private var natural: CGFloat = 320
    /// 字很大时加宽，免得「连接器」拆成两行
    private var width: CGFloat { type > .xxLarge ? min(340, column - 8) : 264 }

    var body: some View {
        let open = shell.menu
        let shape = RoundedRectangle(cornerRadius: open ? 28 : 22, style: .continuous)
        let tall = min(natural, max(200, room - 16))

        ZStack(alignment: .topLeading) {
            ScrollView {
                VStack(spacing: 0) {
                    Color.clear.frame(height: 46)
                    ForEach(Array(Shell.Page.allCases.enumerated()), id: \.element) { i, p in
                        row(p)
                            .offset(y: open ? 0 : -10 - CGFloat(i) * 4)
                    }
                }
                .padding(.bottom, 10)
                .frame(width: width)
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { natural = $0 }
                .frame(width: open ? width : 44, alignment: .topLeading)
            }
            .scrollBounceBehavior(.basedOnSize)
            .scrollIndicators(.hidden)
            .scrollEdgeEffectHidden()
            // 跟外面的玻璃一起变小：关着时要是还占着整块地方，会挡住下面对话里的按钮
            .frame(width: open ? width : 44, height: open ? tall : 44)
            .opacity(open ? 1 : 0)
            .blur(radius: open ? 0 : 6)
            .allowsHitTesting(open)
            .accessibilityHidden(!open)

            Button { withAnimation(Motion.menu) { shell.menu.toggle() } } label: {
                Lines(crossed: open).frame(width: 44, height: 44).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .padding(open ? 4 : 0)
            .accessibilityLabel(open ? "关闭菜单" : "菜单")
            .accessibilityShowsLargeContentViewer { Label("菜单", systemImage: "line.3.horizontal") }
            .accessibilityIdentifier("header.menu")
        }
        .frame(width: open ? width : 44, height: open ? tall : 44, alignment: .topLeading)
        .clipShape(shape)
        // 面板上的空白处也算面板，点了不关。不能给整个面板设 contentShape，那会把里面每个按钮的范围都撑成整块
        .background { if open { Color.clear.contentShape(shape).onTapGesture {}.accessibilityHidden(true) } }
        .floating(shape, solid: Palette.glassButton)
        .glassEffectID("menu", in: ns)
        .accessibilityElement(children: .contain)
        .accessibilityAddTraits(open ? .isModal : [])
        .accessibilityAction(.escape) { withAnimation(Motion.menu) { shell.menu = false } }
    }

    private func row(_ p: Shell.Page) -> some View {
        Button { shell.open(.page(p)) } label: {
            HStack(spacing: 14) {
                Image(systemName: p.symbol).font(.body).frame(width: 26).accessibilityHidden(true)
                Text(p.title).font(.body)
                Spacer(minLength: 8)
                if let n = note(p) {
                    if p == .connectors || p == .browser && store.browsing?.status == .blocked { Circle().fill(Palette.unread).frame(width: 7, height: 7).accessibilityHidden(true) }
                    Text(n).font(.footnote).foregroundStyle(Palette.textSecondary)
                }
            }
            .foregroundStyle(Palette.text)
            .padding(.horizontal, 16)
            .frame(minHeight: 48)
            .contentShape(.rect)
        }
        .buttonStyle(MenuRowStyle())
        .accessibilityIdentifier("menu.\(p.rawValue)")
    }

    private func note(_ p: Shell.Page) -> String? {
        switch p {
        case .connectors:
            let n = store.connectors.filter { $0.status == .expired }.count
            return n == 0 ? nil : "\(n) 个要重连"
        case .upcoming:
            let n = store.reminders.filter { !$0.isDone && !$0.isPaused }.count
            return n == 0 ? nil : "\(n)"
        case .browser:
            switch store.browsing?.status {
            case .working?: return "在操作"
            case .blocked?: return "等你"
            case .user?: return "你在操作"
            default: return nil
            }
        default: return nil
        }
    }

    private struct MenuRowStyle: ButtonStyle {
        func makeBody(configuration: Configuration) -> some View {
            configuration.label
                .background(Palette.text.opacity(configuration.isPressed ? 0.1 : 0), in: RoundedRectangle(cornerRadius: 18, style: .continuous))
                .padding(.horizontal, 6)
        }
    }
}

/// 两条横线，打开时转成叉。截图里线长 20.5、粗 1.8、相距 8.3
private struct Lines: View {
    let crossed: Bool
    var body: some View {
        ZStack {
            Capsule().frame(width: crossed ? 18 : 20.5, height: 1.8).rotationEffect(.degrees(crossed ? 45 : 0)).offset(y: crossed ? 0 : -4.15)
            Capsule().frame(width: crossed ? 18 : 20.5, height: 1.8).rotationEffect(.degrees(crossed ? -45 : 0)).offset(y: crossed ? 0 : 4.15)
        }
        .foregroundStyle(Palette.text)
    }
}
