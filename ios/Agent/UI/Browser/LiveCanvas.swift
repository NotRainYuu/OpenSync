import SwiftUI
import UIKit

/// 网页的画面和手势。图直接换到图层上，不经过 SwiftUI；手指的位置在这里换算成网页里的坐标。
/// 点一下是点，单指拖是滚动，双指放大，按住再拖是拖东西（滑块验证要用）
final class LiveCanvas: UIView, UIGestureRecognizerDelegate {
    /// 能看到网页的那一块。键盘、提示条出来时变小
    var area = CGRect.zero {
        didSet { if area != oldValue { makeRoom() } }
    }
    /// 网页按多大的地方来放。键盘出来时不变，不然字会跟着缩小
    var room = CGSize.zero {
        didSet { if room != oldValue { place(animated: true) } }
    }
    var mine = false {
        didSet { if mine != oldValue { fade { self.shade() } } }
    }
    /// 断了，画面变淡
    var dim = false {
        didSet { if dim != oldValue { fade { self.shade() } } }
    }
    var calm = false
    var onTap: @MainActor (CGPoint) -> Void = { _ in }
    var onEvent: @MainActor (LiveEvent) -> Void = { _ in }

    /// 它在操作时，画面外面一圈淡蓝色的光
    private let glow = UIView()
    private let picture = UIImageView()
    /// 网页有多大
    private var page = CGSize.zero
    private var zoom: CGFloat = 1
    private var origin = CGPoint.zero
    /// 上次点的地方。键盘上来时要把它露出来
    private var spot: CGPoint?
    /// 拖的时候只管一个方向
    private var upright = true
    private static let corner: CGFloat = 12

    override init(frame: CGRect) {
        super.init(frame: frame)
        backgroundColor = .clear
        glow.layer.cornerRadius = Self.corner + 1.5
        glow.layer.shadowOpacity = 0.75
        glow.layer.shadowRadius = 12
        glow.layer.shadowOffset = .zero
        glow.isHidden = true
        picture.contentMode = .scaleAspectFill
        picture.clipsToBounds = true
        picture.layer.cornerRadius = Self.corner
        picture.layer.cornerCurve = .continuous
        picture.isHidden = true
        addSubview(glow)
        addSubview(picture)
        isAccessibilityElement = true
        accessibilityLabel = "网页画面"
        accessibilityIdentifier = "live.picture"

        let tap = UITapGestureRecognizer(target: self, action: #selector(tapped(_:)))
        let pan = UIPanGestureRecognizer(target: self, action: #selector(panned(_:)))
        pan.maximumNumberOfTouches = 1
        pan.allowedScrollTypesMask = .all
        let pinch = UIPinchGestureRecognizer(target: self, action: #selector(pinched(_:)))
        let hold = UILongPressGestureRecognizer(target: self, action: #selector(held(_:)))
        hold.minimumPressDuration = 0.35
        let all: [UIGestureRecognizer] = [tap, pan, pinch, hold]
        for g in all {
            g.delegate = self
            addGestureRecognizer(g)
        }
    }

    required init?(coder: NSCoder) { fatalError("只从代码里创建") }

    override func willMove(toWindow window: UIWindow?) {
        super.willMove(toWindow: window)
        if window == nil { halt() }
    }

    func tint(_ color: UIColor) {
        glow.backgroundColor = color
        glow.layer.shadowColor = color.cgColor
    }

    /// 读屏时点两下：接管
    override func accessibilityActivate() -> Bool {
        guard !mine else { return false }
        onTap(.zero)
        return true
    }

    // MARK: - 摆放

    /// 网页的一个像素在屏幕上有多大
    private var scale: CGFloat {
        guard page.width > 0, page.height > 0, room.width > 0, room.height > 0 else { return 0 }
        return min(room.width / page.width, room.height / page.height) * zoom
    }

    func show(_ image: UIImage, _ size: CGSize) {
        picture.image = image
        guard size != page else { return }
        page = size
        // 换了大小（接管、交还、横过来），从头放好
        zoom = 1
        spot = nil
        origin = area.origin
        place(animated: !picture.isHidden)
    }

    private func place(animated: Bool = false) {
        guard scale > 0, area.width > 0, area.height > 0 else { return }
        origin = clamp(origin)
        let frame = CGRect(x: origin.x, y: origin.y, width: page.width * scale, height: page.height * scale)
        let ring = frame.insetBy(dx: -1.5, dy: -1.5)
        glow.layer.shadowPath = UIBezierPath(roundedRect: CGRect(origin: .zero, size: ring.size), cornerRadius: Self.corner + 1.5).cgPath
        let move = {
            self.picture.frame = frame
            self.glow.frame = ring
        }
        if picture.isHidden {
            // 第一张：放好了再淡入
            move()
            picture.isHidden = false
            glow.isHidden = false
            picture.alpha = 0
            glow.alpha = 0
            fade { self.shade() }
        } else if animated {
            UIView.animate(calm ? Motion.calm : Motion.keyboard) { move() }
        } else {
            move()
        }
    }

    /// 比能看的地方小就居中，比它大就不露边
    private func clamp(_ o: CGPoint) -> CGPoint {
        let w = page.width * scale, h = page.height * scale
        // 差不到 1 点的算正好
        return CGPoint(
            x: w <= area.width + 1 ? area.midX - w / 2 : min(area.minX, max(area.maxX - w, o.x)),
            y: h <= area.height + 1 ? area.midY - h / 2 : min(area.minY, max(area.maxY - h, o.y)))
    }

    /// 键盘上来以后，刚点的那一格还要看得见
    private func makeRoom() {
        if let spot, scale > 0 {
            let y = origin.y + spot.y * scale
            if y < area.minY + 24 || y > area.maxY - 48 { origin.y += area.minY + area.height * 0.35 - y }
        }
        place(animated: true)
    }

    private func shade() {
        picture.alpha = dim ? 0.35 : 1
        glow.alpha = mine || dim ? 0 : 1
    }

    private func fade(_ change: @escaping () -> Void) {
        UIView.animate(withDuration: 0.25, delay: 0, options: [.beginFromCurrentState, .allowUserInteraction], animations: change)
    }

    private func inPage(_ p: CGPoint) -> CGPoint {
        guard scale > 0 else { return .zero }
        return CGPoint(x: ((p.x - origin.x) / scale).rounded(), y: ((p.y - origin.y) / scale).rounded())
    }

    // MARK: - 手势

    /// 系统也在听「往下拖就关掉」：在画面上拖是滚网页，让它等这里的
    func gestureRecognizer(_ g: UIGestureRecognizer, shouldBeRequiredToFailBy other: UIGestureRecognizer) -> Bool {
        (g is UIPanGestureRecognizer || g is UIPinchGestureRecognizer) && other.view !== self
    }

    /// 正在滑的时候碰一下是停住，不算点
    private var braked = false

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        braked = link != nil
        halt()
        super.touchesBegan(touches, with: event)
    }

    @objc private func tapped(_ g: UITapGestureRecognizer) {
        let at = g.location(in: self), p = inPage(at)
        guard !braked, CGRect(origin: .zero, size: page).contains(p) else { return }
        if mine {
            spot = p
            ripple(at)
        }
        onTap(p)
    }

    @objc private func panned(_ g: UIPanGestureRecognizer) {
        switch g.state {
        case .began:
            let d = g.translation(in: self)
            upright = abs(d.y) >= abs(d.x)
            g.setTranslation(.zero, in: self)
        case .changed:
            let d = g.translation(in: self)
            g.setTranslation(.zero, in: self)
            scroll(d, at: g.location(in: self))
        case .ended:
            let v = g.velocity(in: self)
            if hypot(v.x, v.y) > 150 { coast(v, at: g.location(in: self)) }
        default: break
        }
    }

    /// 放大了、键盘挡着时先挪画面，挪到头再滚网页，和 Safari 一样
    private func scroll(_ d: CGPoint, at p: CGPoint) {
        guard scale > 0 else { return }
        var d = d
        if zoom <= 1 { if upright { d.x = 0 } else { d.y = 0 } }
        let was = origin
        origin = CGPoint(x: origin.x + d.x, y: origin.y + d.y)
        place()
        let x = d.x - (origin.x - was.x), y = d.y - (origin.y - was.y)
        if mine, abs(x) + abs(y) > 0.1 { onEvent(.wheel(inPage(p), dx: -x / scale, dy: -y / scale)) }
    }

    @objc private func pinched(_ g: UIPinchGestureRecognizer) {
        guard scale > 0 else { return }
        switch g.state {
        case .began: finger = g.location(in: self)
        case .changed:
            // 松开了一根手指，中心会跳，不能跟
            guard g.numberOfTouches >= 2 else { return }
            let now = g.location(in: self)
            let k = min(max(zoom * g.scale, 1), 5) / zoom
            zoom *= k
            g.scale = 1
            // 两指中间的那一点一直在两指中间
            origin = CGPoint(x: now.x - (finger.x - origin.x) * k, y: now.y - (finger.y - origin.y) * k)
            finger = now
            place()
        default: break
        }
    }

    @objc private func held(_ g: UILongPressGestureRecognizer) {
        guard mine else { return }
        let p = inPage(g.location(in: self))
        switch g.state {
        case .began:
            UIImpactFeedbackGenerator(style: .medium).impactOccurred()
            ripple(g.location(in: self))
            onEvent(.down(p))
        case .changed: onEvent(.move(p))
        case .ended, .cancelled: onEvent(.up(p))
        default: break
        }
    }

    // MARK: - 惯性

    private var link: CADisplayLink?
    private var speed = CGPoint.zero
    private var finger = CGPoint.zero

    private func coast(_ v: CGPoint, at p: CGPoint) {
        halt()
        speed = v
        finger = p
        let l = CADisplayLink(target: self, selector: #selector(step(_:)))
        l.add(to: .main, forMode: .common)
        link = l
    }

    @objc private func step(_ l: CADisplayLink) {
        let t = CGFloat(l.targetTimestamp - l.timestamp)
        scroll(CGPoint(x: speed.x * t, y: speed.y * t), at: finger)
        // 和系统列表的减速一样：每毫秒剩 0.998
        let left = CGFloat(pow(0.998, Double(t) * 1000))
        speed = CGPoint(x: speed.x * left, y: speed.y * left)
        if hypot(speed.x, speed.y) < 25 { halt() }
    }

    private func halt() {
        link?.invalidate()
        link = nil
    }

    // MARK: - 点了一下

    /// 网页要过一会儿才有反应，先让人看到点在哪
    private func ripple(_ p: CGPoint) {
        let dot = UIView(frame: CGRect(x: p.x - 18, y: p.y - 18, width: 36, height: 36))
        dot.backgroundColor = UIColor.gray.withAlphaComponent(0.4)
        dot.layer.cornerRadius = 18
        dot.isUserInteractionEnabled = false
        addSubview(dot)
        if !calm { dot.transform = CGAffineTransform(scaleX: 0.5, y: 0.5) }
        UIView.animate(withDuration: 0.4, delay: 0, options: [.curveEaseOut, .allowUserInteraction]) {
            dot.transform = .identity
            dot.alpha = 0
        } completion: { _ in
            dot.removeFromSuperview()
        }
    }
}

/// 放进 SwiftUI 里
struct LiveScreen: UIViewRepresentable {
    @Environment(\.accessibilityReduceMotion) private var calm
    @Environment(\.colorScheme) private var scheme
    let live: Live
    let mine: Bool
    let dim: Bool
    let area: CGRect
    let room: CGSize
    let tap: @MainActor (CGPoint) -> Void

    func makeUIView(context: Context) -> LiveCanvas {
        let v = LiveCanvas()
        v.onEvent = { [live] in live.send($0) }
        live.draw { [weak v] image, size in v?.show(image, size) }
        return v
    }

    func updateUIView(_ v: LiveCanvas, context: Context) {
        v.calm = calm
        v.onTap = tap
        v.tint(UIColor(Palette.link).resolvedColor(with: UITraitCollection(userInterfaceStyle: scheme == .dark ? .dark : .light)))
        v.accessibilityHint = mine ? nil : "点两下接管"
        v.room = room
        v.area = area
        v.mine = mine
        v.dim = dim
    }
}
