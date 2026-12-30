import SwiftUI

/// 开着的实时画面：收画面和状态、接管和交还、把手势和打字按先后送过去。
/// 图不放进可观察的属性，来一张直接画一张，界面不用跟着每秒重算几十遍
@MainActor @Observable
final class Live {
    enum Phase: Equatable {
        case opening
        case on
        /// 断了，正在重连。最后一张图还在
        case lost
        /// 浏览器被关掉了
        case closed
        case failed(APIError)
    }

    private(set) var phase = Phase.opening
    private(set) var page = LivePage()
    /// 是不是你在操作。点了就算，不等服务器回话
    private(set) var mine = false

    /// 手机上能放网页的大小，接管时网页就排成这么大
    @ObservationIgnored var room = CGSize.zero
    @ObservationIgnored private var side: CGFloat = 0
    @ObservationIgnored private var scale: CGFloat = 2
    @ObservationIgnored private var store: AgentStore?
    @ObservationIgnored private var feed: LiveFeed?
    /// 第几次连接。旧的那次晚到的东西不要
    @ObservationIgnored private var round = 0
    @ObservationIgnored private var wait = 0.5
    @ObservationIgnored private var again: Task<Void, Never>?
    @ObservationIgnored private var later: Task<Void, Never>?
    /// 在后台，或者已经离开了
    @ObservationIgnored private var paused = true

    @ObservationIgnored private var paint: (UIImage, CGSize) -> Void = { _, _ in }
    @ObservationIgnored private var last: (UIImage, CGSize)?
    var hasPicture: Bool { last != nil }

    /// 画面交给谁画。换了一个就把最后那张给它
    func draw(on paint: @escaping (UIImage, CGSize) -> Void) {
        self.paint = paint
        if let last { paint(last.0, last.1) }
    }

    // MARK: - 开始和停下

    /// takes：一打开就接管。先接管再看画面：浏览器可能早就关了，接管时服务器才会回到原来那一页
    func start(_ store: AgentStore, side: CGFloat, scale: CGFloat, takes: Bool) {
        self.store = store
        self.side = side
        self.scale = scale
        paused = false
        if takes { control(true) } else { connect() }
    }

    /// 去了后台、离开这一页
    func pause() {
        paused = true
        again?.cancel()
        feed?.stop()
        feed = nil
        round += 1
    }

    func resume() {
        guard paused, store != nil else { return }
        paused = false
        // 关掉了的，不自己打开
        if phase == .closed { return }
        if phase == .on { phase = .lost }
        wait = 0.5
        connect()
    }

    /// 关掉以后、出错以后，再打开
    func reopen() {
        let closed = phase == .closed
        phase = .opening
        wait = 0.5
        // 关掉以后是你自己要打开的，直接由你操作
        if closed { control(true) } else { connect() }
    }

    private func connect() {
        guard !paused, feed == nil, let store else { return }
        #if DEBUG
        if store.isPreview { return pretend(.control(mine)) }
        #endif
        guard let request = store.liveRequest(side: side, scale: scale) else { return }
        round += 1
        let turn = round
        let f = LiveFeed(request) { [weak self] e in
            DispatchQueue.main.async { [weak self] in
                MainActor.assumeIsolated { self?.take(e, turn) }
            }
        }
        feed = f
        f.start()
    }

    private func take(_ e: LiveFeed.Event, _ turn: Int) {
        guard turn == round, feed != nil else { return }
        switch e {
        case let .page(p):
            wait = 0.5
            if p != page { page = p }
            if !asking, mine != (p.control == "user") { withAnimation(Motion.morph) { mine.toggle() } }
            if hasPicture { shown() }
            nudge()
        case let .frame(image, size):
            last = (image, size)
            paint(image, size)
            shown()
        case let .ended(why):
            feed = nil
            dropped(why)
        }
    }

    private func shown() {
        guard phase != .on else { return }
        withAnimation(Motion.calm) { phase = .on }
        nudge()
    }

    private func dropped(_ why: APIError) {
        // 刚关掉的，不要一连又把它打开
        if why.code == "closed" {
            withAnimation(Motion.calm) {
                phase = .closed
                mine = false
            }
            return
        }
        // 没装 Chrome、演示模式：再连也一样
        if why.isRefusal || why.code == "no_browser" {
            withAnimation(Motion.calm) { phase = .failed(why) }
            return
        }
        withAnimation(Motion.calm) { phase = .lost }
        let pause = wait
        wait = min(wait * 2, 8)
        again?.cancel()
        again = Task {
            try? await Task.sleep(for: .seconds(pause))
            guard !Task.isCancelled, let store else { return }
            // 别处把浏览器关了：一连就又打开了，所以先停下，等你点
            if hasPicture, store.link == .online, !store.browser.open {
                gone()
            } else {
                connect()
            }
        }
    }

    /// 浏览器没了（在别处关掉、自己崩了）：连着也不会再有画面，停下来等你点
    func gone() {
        guard phase == .on || phase == .lost else { return }
        again?.cancel()
        feed?.stop()
        feed = nil
        round += 1
        withAnimation(Motion.calm) {
            phase = .closed
            mine = false
        }
        nudge()
    }

    /// 和 Recheck 一样：两次变化挨得很近时，SwiftUI 有时漏掉后一次，停下来以后再通知一遍
    private func nudge() {
        later?.cancel()
        later = Task {
            try? await Task.sleep(for: .milliseconds(80))
            guard !Task.isCancelled else { return }
            withMutation(keyPath: \.page) {}
            withMutation(keyPath: \.mine) {}
            withMutation(keyPath: \.phase) {}
        }
    }

    // MARK: - 你做的事

    /// 接管、交还、点和打字排成一队，前一件到了才发后一件
    private enum Job {
        case control(Bool)
        case events([LiveEvent])
    }
    @ObservationIgnored private var jobs: [Job] = []
    @ObservationIgnored private var worker: Task<Void, Never>?
    /// 刚点了接管或交还，服务器还没回话
    @ObservationIgnored private var asking = false

    func control(_ user: Bool) {
        asking = true
        withAnimation(Motion.morph) { mine = user }
        jobs.append(.control(user))
        work()
    }

    /// 横过来以后，网页跟着换大小
    func resize() {
        if mine { control(true) }
    }

    func send(_ e: LiveEvent) {
        if case .events(var list)? = jobs.last, list.count < 100 {
            if let both = list.last?.merged(e) { list[list.count - 1] = both } else { list.append(e) }
            jobs[jobs.count - 1] = .events(list)
        } else {
            jobs.append(.events([e]))
        }
        work()
    }

    /// 网页的确认框，回答了就先收起来
    func answer(_ ok: Bool) {
        page.dialog = nil
        send(.dialog(ok))
    }

    private func work() {
        guard worker == nil else { return }
        worker = Task {
            while let job = jobs.first {
                // 滚动和拖动攒一小会儿再发；点一下、打的字马上发
                if case let .events(list) = job, list.allSatisfy(\.flows) { try? await Task.sleep(for: .milliseconds(40)) }
                if !jobs.isEmpty { await run(jobs.removeFirst()) }
            }
            worker = nil
        }
    }

    private func run(_ job: Job) async {
        guard let store else { return }
        #if DEBUG
        if store.isPreview { return pretend(job) }
        #endif
        do {
            switch job {
            case let .control(user):
                let now = try await store.control(user: user, size: room, scale: scale)
                // 后面还排着一次的，以那一次为准
                if !jobs.contains(where: { if case .control = $0 { true } else { false } }) {
                    asking = false
                    if mine != (now.control == "user") { withAnimation(Motion.morph) { mine.toggle() } }
                }
                connect()
            case let .events(list):
                try await store.play(list)
            }
        } catch {
            jobs = []
            asking = false
            let why = error as? APIError
            // 刚好被它接过去了：画面上看得出来，不用报错
            let lost = why?.code == "control"
            withAnimation(Motion.morph) { mine = !lost && page.control == "user" }
            if lost { return }
            if feed == nil, let why { dropped(why) } else { store.show(error) }
        }
    }

    // MARK: - 界面测试

    #if DEBUG
    /// 样例里没有服务器：自己画一张网页，点了就出输入框
    private func pretend(_ job: Job) {
        switch job {
        case let .control(user):
            asking = false
            mine = user
            page.url = "https://www.dticket.railway.co.th/"
            page.control = user ? "user" : "agent"
            page.focus = nil
        case let .events(list):
            for e in list {
                switch e {
                case .click: page.focus = LivePage.Focus(kind: .email, label: "邮箱", value: "")
                case let .fill(s, go):
                    if !go {
                        page.focus?.value = s
                    } else if page.focus?.kind == .email {
                        page.focus = LivePage.Focus(kind: .password, label: "密码")
                    } else {
                        page.focus = nil
                    }
                default: break
                }
            }
        }
        let size = mine && room.width > 0 ? room : CGSize(width: 1280, height: 800)
        guard let image = SamplePage(wide: !mine).image(size) else { return }
        last = (image, size)
        paint(image, size)
        phase = .on
    }
    #endif
}

/// 实时画面的数据：一段接一段，每段是 4 个字节的长度、1 个字节的种类、内容。
/// 在自己的队列里拆开和解码，只把画好的图交出去；来不及画的旧画面直接丢掉
final class LiveFeed: NSObject, URLSessionDataDelegate, @unchecked Sendable {
    enum Event: @unchecked Sendable {
        case page(LivePage)
        case frame(UIImage, CGSize)
        case ended(APIError)
    }

    private let tell: @Sendable (Event) -> Void
    private let request: URLRequest
    private let queue = OperationQueue()
    private let painter = DispatchQueue(label: "agent.live.paint", qos: .userInitiated)
    private var task: URLSessionDataTask?
    /// 收到但还没拆完的。只在 queue 里用
    private var got = Data()
    /// 下面两个由锁管着
    private let lock = NSLock()
    private var next: Data?
    private var painting = false

    init(_ request: URLRequest, tell: @escaping @Sendable (Event) -> Void) {
        self.request = request
        self.tell = tell
        super.init()
        queue.maxConcurrentOperationCount = 1
    }

    func start() {
        let c = URLSessionConfiguration.ephemeral
        c.requestCachePolicy = .reloadIgnoringLocalCacheData
        let session = URLSession(configuration: c, delegate: self, delegateQueue: queue)
        let t = session.dataTask(with: request)
        task = t
        t.resume()
        // 这一次收完就放掉，不然它会一直抓着这里
        session.finishTasksAndInvalidate()
    }

    func stop() { task?.cancel() }

    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive data: Data) {
        got.append(data)
        if (dataTask.response as? HTTPURLResponse)?.statusCode == 200 { split() }
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        let status = (task.response as? HTTPURLResponse)?.statusCode ?? 0
        tell(.ended(status == 0 || status == 200 ? .offline : API.refusal(got, status)))
    }

    private func split() {
        var at = 0
        var picture: Data?
        while got.count - at >= 5 {
            let size = number(at, 4)
            // 长度不对，说明接不上了
            guard size < 40_000_000 else {
                task?.cancel()
                return
            }
            guard got.count - at - 5 >= size else { break }
            let body = got.subdata(in: (at + 5)..<(at + 5 + size))
            switch got[at + 4] {
            // 一起到了几张，只画最新的
            case 1: picture = body
            case 2: if let p = try? JSONDecoder().decode(LivePage.self, from: body) { tell(.page(p)) }
            default: break
            }
            at += 5 + size
        }
        if at > 0 { got = got.subdata(in: at..<got.count) }
        if let picture { queuePaint(picture) }
    }

    /// 从 at 开始的 n 个字节，大端
    private func number(_ at: Int, _ n: Int) -> Int {
        (0..<n).reduce(0) { $0 << 8 | Int(got[at + $1]) }
    }

    private func queuePaint(_ d: Data) {
        lock.lock()
        next = d
        let busy = painting
        painting = true
        lock.unlock()
        if !busy { painter.async { self.paintAll() } }
    }

    private func pop() -> Data? {
        lock.lock()
        defer { lock.unlock() }
        let d = next
        next = nil
        if d == nil { painting = false }
        return d
    }

    private func paintAll() {
        while let d = pop() {
            // 网页的宽和高各 2 个字节，后面是 JPEG
            guard d.count > 4, let image = UIImage(data: d.subdata(in: 4..<d.count)) else { continue }
            let size = CGSize(width: Int(d[0]) << 8 | Int(d[1]), height: Int(d[2]) << 8 | Int(d[3]))
            guard size.width > 0, size.height > 0 else { continue }
            // 现在就解码，不留到主线程上画的时候
            tell(.frame(image.preparingForDisplay() ?? image, size))
        }
    }
}
