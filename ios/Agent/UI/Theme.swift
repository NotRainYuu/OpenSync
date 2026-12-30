import SwiftUI

/// 尺寸，见 shared/DESIGN.md 第 2 节。气泡宽度按截图量的：402 宽的屏幕上最宽 347
enum Metric {
    static let edge: CGFloat = 16
    static let column: CGFloat = 700
    static let radius: CGFloat = 24
    static let joined: CGFloat = 6
    static let agentWidth: CGFloat = 0.938
    static let userWidth: CGFloat = 0.847
}

// MARK: - 玻璃

/// 浮在内容上面的一层。系统开了「降低透明度」时换成实色
private struct Floating<S: InsettableShape>: ViewModifier {
    @Environment(\.accessibilityReduceTransparency) private var solid
    var shape: S
    var fill: Color
    var tint: Color?
    var interactive: Bool

    func body(content: Content) -> some View {
        if solid {
            content
                .background(tint ?? fill, in: shape)
                .overlay { shape.strokeBorder(Palette.composerEdge, lineWidth: 1) }
        } else {
            content.glassEffect(glass, in: shape)
        }
    }

    private var glass: Glass {
        let g = Glass.regular.tint(tint)
        return interactive ? g.interactive() : g
    }
}

extension View {
    /// solid 是「降低透明度」时用的实色
    func floating(_ shape: some InsettableShape, solid: Color, tint: Color? = nil, interactive: Bool = true) -> some View {
        modifier(Floating(shape: shape, fill: solid, tint: tint, interactive: interactive))
    }

    /// 正文的行高
    func bodyText() -> some View {
        font(.body).lineHeight(.multiple(factor: 1.38))
    }

    /// 看起来小、点起来够大
    func hit(_ grow: CGFloat) -> some View {
        contentShape(Rectangle().inset(by: -grow))
    }
}

// MARK: - 按钮

/// 气泡里的胶囊按钮，高 36，能点的范围有 44
struct PillStyle: ButtonStyle {
    enum Kind { case quiet, strong, danger }
    var kind = Kind.quiet
    var wide = true
    var height: CGFloat = 36

    func makeBody(configuration: Configuration) -> some View {
        Pill(configuration: configuration, kind: kind, wide: wide, height: height)
    }

    private struct Pill: View {
        @Environment(\.isEnabled) private var enabled
        let configuration: ButtonStyleConfiguration
        let kind: Kind
        let wide: Bool
        let height: CGFloat

        private var fill: Color {
            switch kind {
            case .quiet: Palette.bubbleControl
            case .strong: Palette.accent
            case .danger: Palette.danger
            }
        }

        private var ink: Color {
            switch kind {
            case .quiet: Palette.text
            case .strong: Palette.userText
            // 深色里危险色很亮，字用黑；浅色里反过来
            case .danger: Palette.background
            }
        }

        var body: some View {
            configuration.label
                .font(.subheadline.weight(.medium))
                .multilineTextAlignment(.center)
                .foregroundStyle(ink)
                .padding(.horizontal, 14)
                .padding(.vertical, 6)
                .frame(maxWidth: wide ? .infinity : nil, minHeight: height)
                .background(fill, in: RoundedRectangle(cornerRadius: height / 2, style: .continuous))
                .opacity(enabled ? 1 : 0.5)
                .brightness(configuration.isPressed ? 0.06 : 0)
                .scaleEffect(configuration.isPressed ? 0.97 : 1)
                .animation(Motion.tap, value: configuration.isPressed)
                .hit(max(0, (44 - height) / 2))
        }
    }
}

/// 一行小字的按钮
struct QuietTextStyle: ButtonStyle {
    var color = Palette.textSecondary
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.footnote)
            .foregroundStyle(color)
            .opacity(configuration.isPressed ? 0.5 : 1)
            .frame(minWidth: 44, minHeight: 28)
            .hit(8)
    }
}

/// 开关：打开时砖红
struct Switch<Label: View>: View {
    @Binding var isOn: Bool
    @ViewBuilder var label: Label
    var body: some View {
        Toggle(isOn: $isOn) { label }.tint(Palette.accent)
    }
}

extension Switch where Label == Text {
    init(_ title: String, isOn: Binding<Bool>) {
        self.init(isOn: isOn) { Text(title) }
    }
}

// MARK: - 图标

/// 连接器图标：品牌用官方原图，没有品牌的用系统图标
struct ConnectorIcon: View {
    @Environment(\.colorScheme) private var scheme
    var icon: String
    var size: CGFloat = 44

    /// 白底的原图，浅色模式里要加一条细线才看得出边
    private static let white: Set<String> = [
        "agoda", "airtable", "figma", "github", "gmail", "googlecalendar", "googledrive", "googlemaps", "notion", "telegram", "youtube",
    ]

    private var shape: RoundedRectangle { RoundedRectangle(cornerRadius: size * 0.224, style: .continuous) }
    private var brand: String? { icon.hasPrefix("brand:") ? String(icon.dropFirst(6)) : nil }

    private var symbol: String {
        switch icon {
        case "symbol:mail": "envelope.fill"
        case "symbol:phone": "phone.fill"
        case "symbol:globe": "globe"
        default: "powerplug.fill"
        }
    }

    var body: some View {
        Group {
            if let brand, let image = UIImage(named: "brand-\(brand)") {
                Image(uiImage: image).resizable().interpolation(.high).scaledToFit()
            } else {
                Image(systemName: symbol)
                    .font(.system(size: size * 0.44, weight: .medium))
                    .foregroundStyle(Palette.text)
                    .frame(width: size, height: size)
                    .background(Palette.bubbleControl)
            }
        }
        .frame(width: size, height: size)
        .clipShape(shape)
        .overlay {
            if scheme == .light, let brand, Self.white.contains(brand) { shape.strokeBorder(Palette.hairline, lineWidth: 1) }
        }
        .accessibilityHidden(true)
    }
}

/// 服务器上的图片，带令牌取
struct RemoteImage<Placeholder: View>: View {
    @Environment(AgentStore.self) private var store
    var path: String
    var contentMode: ContentMode = .fill
    @ViewBuilder var placeholder: Placeholder
    @State private var image: UIImage?

    var body: some View {
        ZStack {
            // 看过的图马上就有，不用先闪一下底色
            if let image = image ?? store.cachedImage(path) {
                Image(uiImage: image).resizable().aspectRatio(contentMode: contentMode).id(ObjectIdentifier(image)).transition(.opacity)
            } else {
                placeholder
            }
        }
        // 没取到的，隔一会儿再试几次；断过线的，连上以后再试
        .task(id: [path, store.link == .online ? "online" : ""]) {
            for pause in [1.0, 2, 4, 8, 0] {
                if let loaded = await store.loadImage(path) {
                    if loaded !== image { withAnimation(Motion.calm) { image = loaded } }
                    return
                }
                guard pause > 0, (try? await Task.sleep(for: .seconds(pause))) != nil else { return }
            }
        }
    }
}

/// 它的头像。没设的时候用名字里的一个字
struct AvatarView: View {
    @Environment(AgentStore.self) private var store
    @Environment(\.accessibilityReduceMotion) private var calm
    var size: CGFloat = 67
    var thinking = false

    private var letter: String {
        let n = store.displayName
        guard let c = n.unicodeScalars.first(where: { $0.value > 0x2E7F }) != nil ? n.last : n.first else { return "A" }
        return String(c).uppercased()
    }

    var body: some View {
        Group {
            if let path = store.avatarPath {
                RemoteImage(path: path) { Palette.bubbleControl }
            } else {
                ZStack {
                    LinearGradient(colors: [Palette.accentEdge, Palette.accentFill], startPoint: .top, endPoint: .bottom)
                    Text(letter).font(.system(size: size * 0.42, weight: .semibold)).foregroundStyle(Palette.userText)
                }
            }
        }
        .frame(width: size, height: size)
        .clipShape(.circle)
        .background {
            if thinking {
                PhaseAnimator([false, true]) { on in
                    Circle()
                        .stroke(Palette.accent, lineWidth: 3)
                        .padding(calm ? -4 : on ? -6 : -2)
                        .opacity(calm ? 1 : on ? 0.35 : 1)
                } animation: { _ in .easeInOut(duration: 1.3) }
                .transition(.opacity)
            }
        }
        .accessibilityHidden(true)
    }
}

// MARK: - 布局

/// 一条气泡：靠左或靠右，最宽 maxWidth，内容短就收窄
struct Side: Layout {
    var trailing = false
    var maxWidth: CGFloat

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let w = proposal.width ?? maxWidth
        let s = subviews.first?.sizeThatFits(ProposedViewSize(width: min(w, maxWidth), height: nil)) ?? .zero
        return CGSize(width: w, height: s.height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let p = ProposedViewSize(width: min(bounds.width, maxWidth), height: nil)
        subviews.first?.place(
            at: CGPoint(x: trailing ? bounds.maxX : bounds.minX, y: bounds.minY), anchor: trailing ? .topTrailing : .topLeading, proposal: p)
    }
}

/// 一行放不下就换行
struct Flow: Layout {
    var spacing: CGFloat = 8

    private func arrange(_ width: CGFloat, _ subviews: Subviews) -> (points: [CGPoint], size: CGSize) {
        var points: [CGPoint] = []
        var x: CGFloat = 0, y: CGFloat = 0, row: CGFloat = 0, widest: CGFloat = 0
        for v in subviews {
            let s = v.sizeThatFits(ProposedViewSize(width: width, height: nil))
            if x > 0, x + s.width > width {
                x = 0
                y += row + spacing
                row = 0
            }
            points.append(CGPoint(x: x, y: y))
            x += s.width + spacing
            row = max(row, s.height)
            widest = max(widest, x - spacing)
        }
        return (points, CGSize(width: widest, height: y + row))
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        arrange(proposal.width ?? .infinity, subviews).size
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        for (v, p) in zip(subviews, arrange(bounds.width, subviews).points) {
            v.place(at: CGPoint(x: bounds.minX + p.x, y: bounds.minY + p.y), proposal: ProposedViewSize(width: bounds.width, height: nil))
        }
    }
}

// MARK: - 时间和钱

enum Fmt {
    private static func formatter(_ format: String) -> DateFormatter {
        let f = DateFormatter()
        f.locale = Locale(identifier: "zh_CN")
        f.dateFormat = format
        return f
    }
    private static let hm = formatter("H:mm")
    private static let md = formatter("M 月 d 日")
    private static let weekday = formatter("EEE")

    static func clock(_ d: Date) -> String { hm.string(from: d) }

    static func day(_ d: Date) -> String {
        let cal = Calendar.current
        if cal.isDateInToday(d) { return "今天" }
        if cal.isDateInTomorrow(d) { return "明天" }
        if cal.isDateInYesterday(d) { return "昨天" }
        return "\(md.string(from: d)) \(weekday.string(from: d))"
    }

    static func dayAndClock(_ d: Date) -> String { "\(day(d)) \(clock(d))" }

    static func when(_ r: Reminder) -> String {
        if let w = r.when, !w.isEmpty { return w }
        let t = clock(r.date)
        switch r.repeat {
        case .daily: return "每天 \(t)"
        case .weekdays: return "工作日 \(t)"
        case .weekly: return "每\(weekday.string(from: r.date)) \(t)"
        case .monthly: return "每月 \(r.day ?? Calendar.current.component(.day, from: r.date)) 日 \(t)"
        case nil: return dayAndClock(r.date)
        }
    }

    static func name(_ r: Reminder.Repeat?) -> String {
        switch r {
        case nil: "不重复"
        case .daily: "每天"
        case .weekdays: "工作日"
        case .weekly: "每周"
        case .monthly: "每月"
        }
    }

    static func money(_ v: Double, _ currency: String) -> String {
        currency + v.formatted(.number.precision(.fractionLength(0...2)))
    }

    static func bytes(_ n: Int) -> String {
        Int64(n).formatted(.byteCount(style: .file))
    }

    static func length(from a: Millis, to b: Millis) -> String {
        let s = max(0, Int((b - a) / 1000))
        return s < 60 ? "\(s) 秒" : "\(s / 60) 分 \(s % 60) 秒"
    }
}
