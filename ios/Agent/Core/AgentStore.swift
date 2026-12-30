import SwiftUI
import UIKit

/// 界面唯一的数据来源。界面只读这里的属性、只调这里的方法，不直接碰网络。
@MainActor @Observable
final class AgentStore {
    enum Link: Equatable {
        /// 还没和服务器配对
        case unpaired
        case connecting
        case online
        case offline(String)
    }

    struct Toast: Equatable, Identifiable {
        let id = UUID()
        var text: String
        var isError = false
        /// 点了就跳到对话里的这一条
        var item: Item.ID?
    }

    /// 选好但还没发出去的图片或文件
    struct Draft: Identifiable, Equatable {
        let id = UUID()
        var name: String
        var mime: String
        var data: Data
        var isImage: Bool { mime.hasPrefix("image/") }
    }

    /// 你说的一句话，连同附件
    struct Message: Equatable {
        var text: String
        var files: [Draft]
        /// 点的是建议回答
        var fromReply = false
    }

    private(set) var link: Link = .unpaired
    /// 连不上的原因。重连时 link 会在「连接中」和「断线」之间来回变，这里等真的连上才清掉
    private(set) var trouble: String?
    var lost: Bool { trouble != nil }
    /// 配对被别的设备取消了，不是你自己断开的
    private(set) var removed = false
    /// 已经拿到过一次数据，可以显示对话
    private(set) var ready = false
    private(set) var items: [Item] = []
    private(set) var hasMore = false
    private(set) var run = RunState()
    private(set) var connectors: [Connector] = []
    private(set) var reminders: [Reminder] = []
    private(set) var activities: [Activity] = []
    private(set) var memories: [Memory] = []
    private(set) var grants: [Grant] = []
    private(set) var persona = Persona()
    private(set) var prefs = Prefs()
    private(set) var ai = AiState()
    /// 它自己的浏览器
    private(set) var browser = BrowserState()
    /// 挪到最下面的浏览器卡片：新的一条 → 原来那一条。对话里还算同一行，不重新出现
    private(set) var moved: [Item.ID: Item.ID] = [:]
    private(set) var demo = false
    private(set) var version = ""
    /// 还没被服务器确认的消息，界面可以显示得淡一点
    private(set) var sending: Set<Item.ID> = []
    /// 没发出去的消息，点一下可以重发
    private(set) var unsent: Set<Item.ID> = []
    /// 刚点过的卡片按钮，等服务器回应时用来防止重复点
    private(set) var acting: Set<Item.ID> = []
    /// 服务器还没给出地址的附件，先用手机里的显示
    private(set) var localFiles: [Item.ID: [Draft]] = [:]
    /// 服务器不肯收的，放回输入框让你改
    var returned: Message?
    var toast: Toast?
    /// 它刚说的话。你在别的页面、或者翻到了上面，才要弹出来
    private(set) var notice: Toast?

    /// 在别的页面点了「跳到对话里那一条」
    var focusedItem: Item.ID?

    private(set) var server: Server?
    private var api: API? { server.map(API.init(server:)) }
    private var seq = 0
    /// 漏了事件，要整份重新取
    private var stale = false
    private var loop: Task<Void, Never>?
    private var login: LoginSession?
    let isPreview: Bool

    init(preview: Bool = false) {
        isPreview = preview
        if preview { return }
        server = Keychain.load()
        #if DEBUG
        // 界面测试时直接给地址和令牌：-server http://127.0.0.1:8787 -token xxx
        let d = UserDefaults.standard
        if let u = d.string(forKey: "server").flatMap(URL.init(string:)), let t = d.string(forKey: "token") {
            server = Server(url: u, token: t)
            // 上一个用例没发出去的不要带过来，除非要看的就是这个
            if !d.bool(forKey: "keep") { Outbox.clear() }
        }
        #endif
        guard server != nil else {
            Outbox.clear()
            return
        }
        link = .connecting
        for (l, data) in Outbox.load() {
            let files = zip(l.files, data).map { Draft(name: $0.name, mime: $0.mime, data: $1) }
            drafts[l.id] = Message(text: l.text, files: files, fromReply: l.fromReply)
            if !files.isEmpty { localFiles[l.id] = files }
            unsent.insert(l.id)
            items.append(Item(id: l.id, at: l.at, kind: .user, text: l.text))
        }
    }

    // MARK: - 读

    func connector(_ id: String?) -> Connector? { id.flatMap { i in connectors.first { $0.id == i } } }
    func reminder(_ id: String) -> Reminder? { reminders.first { $0.id == id } }
    func item(_ id: Item.ID) -> Item? { items.first { $0.id == id } }

    /// 显示用的名字，没取名时叫「Agent」
    var displayName: String { persona.name.isEmpty ? "OpenSync" : persona.name }

    /// 建议回答只在最后一条是它说的话、而且没有在忙的时候显示
    var activeReplies: (itemID: Item.ID, texts: [String])? {
        guard !run.isBusy, let last = items.last(where: { $0.kind != .card }), last.kind == .agent,
            let r = last.replies, !r.isEmpty
        else { return nil }
        return (last.id, r)
    }

    /// 有卡片在等你点，或者有连接过期了：右上角亮蓝点
    var needsAttention: Bool { connectors.contains { $0.status == .expired } }

    /// 头像地址；界面用 `loadImage` 取，因为要带令牌
    var avatarPath: String? { persona.avatar }

    private static let images = NSCache<NSString, UIImage>()
    func cachedImage(_ path: String) -> UIImage? { Self.images.object(forKey: path as NSString) }
    func loadImage(_ path: String) async -> UIImage? {
        if let hit = cachedImage(path) { return hit }
        guard let api, let d = try? await api.call("GET", path), let img = UIImage(data: d) else { return nil }
        Self.images.setObject(img, forKey: path as NSString)
        return img
    }

    /// 把对话里的文件下载到临时文件夹，交给系统的预览打开
    func download(_ f: FileRef) async -> URL? {
        guard let api else { return nil }
        let folder = FileManager.default.temporaryDirectory.appending(path: "files/\(f.id)")
        // 名字里可能有斜杠，只留最后一段
        let name = (f.name as NSString).lastPathComponent
        let file = folder.appending(path: name.isEmpty || name == "/" ? "文件" : name)
        if FileManager.default.fileExists(atPath: file.path) { return file }
        do {
            let d = try await api.call("GET", f.url, wait: 60)
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            try d.write(to: file, options: .atomic)
            return file
        } catch {
            show(error)
            return nil
        }
    }

    /// 正在办的那张浏览器卡片
    var browsing: BrowserCard? { browserCard(browser.itemId) }
    func browserCard(_ id: Item.ID?) -> BrowserCard? {
        if let id, case let .browser(c)? = item(id)?.card { c } else { nil }
    }

    // MARK: - 连接服务器

    func pair(address: String, code: String) async throws {
        let s = try await API.pair(address: address, code: code, device: UIDevice.current.name)
        // 等回应的这几秒里，可能又连回了原来那台
        forget()
        Keychain.save(s)
        server = s
        link = .connecting
        start()
    }

    func unpair() {
        forget()
        Keychain.save(nil)
        LocalNotifications.schedule([])
        server = nil
        link = .unpaired
    }

    /// 原来那台服务器上的东西，一样都不带到下一台
    private func forget() {
        stop()
        items = []
        sending = []
        unsent = []
        acting = []
        drafts = [:]
        localFiles = [:]
        doing = [:]
        lastPost = nil
        returned = nil
        run = RunState()
        browser = BrowserState()
        moved = [:]
        leaving = nil
        seq = 0
        stale = false
        ready = false
        trouble = nil
        removed = false
        Self.images.removeAllObjects()
        Outbox.clear()
    }

    /// App 回到前台时调用
    func start() {
        #if DEBUG
        if isPreview { return drawSamples() }
        #endif
        guard !isPreview, server != nil, loop == nil else { return }
        // 可能刚去系统设置里打开了通知；重复的提醒也要接着往后排
        if ready { LocalNotifications.schedule(reminders) }
        loop = Task { [weak self] in await self?.keepInSync() }
    }

    /// 问一次能不能发通知。刚刚允许的，把已经定好的提醒排进去：没允许之前排的，系统一条都不收
    func allowNotifications() async {
        if server != nil, await LocalNotifications.ask() { LocalNotifications.schedule(reminders) }
    }

    /// App 进入后台时调用
    func stop() {
        loop?.cancel()
        loop = nil
    }

    private func keepInSync() async {
        var wait = 0.5
        while !Task.isCancelled {
            guard let api else { return }
            do {
                if link != .online { link = .connecting }
                // 手里已经有的，重连时只补漏掉的事件：正在看的旧消息不会没掉
                if !ready || stale {
                    let s = try await api.get(AgentState.self, "/v1/state", wait: 12)
                    try Task.checkCancellation()
                    apply(s)
                    stale = false
                    online()
                }
                for try await event in api.events(since: seq) {
                    guard let event else {
                        online()
                        wait = 0.5
                        tellZone(api)
                        continue
                    }
                    if case .reset = event.body { stale = true }
                    if event.seq > seq + 1 { stale = true }
                    if stale { break }
                    if event.seq <= seq { continue }
                    seq = event.seq
                    apply(event.body)
                }
            } catch is CancellationError {
                return
            } catch let e as APIError where e.code == "auth" {
                unpair()
                removed = true
                return
            } catch {
                if Task.isCancelled { return }
                let why = (error as? APIError)?.message ?? APIError.offline.message
                link = .offline(why)
                trouble = why
            }
            try? await Task.sleep(for: .seconds(wait))
            wait = min(wait * 2, 15)
        }
    }

    private func online() {
        if link != .online { link = .online }
        if trouble != nil { trouble = nil }
    }

    /// 提醒和日程都按手机的时区算，出远门以后也跟着变
    private func tellZone(_ api: API) {
        let zone = TimeZone.current.identifier
        if prefs.timezone != zone { Task { _ = try? await api.call("PATCH", "/v1/prefs", ["timezone": zone]) } }
    }

    private func apply(_ s: AgentState) {
        seq = s.seq
        // 其实已经收到了，只是回执没到
        for i in s.items { settle(i) }
        // 本地还没发出去的消息留着
        func waits(_ i: Item) -> Bool { sending.contains(i.id) || unsent.contains(i.id) }
        let local = items.filter(waits)
        // 往上翻出来的旧消息也留着，正在看的地方才不会没掉
        var older: [Item] = []
        if s.hasMore, let first = s.items.first?.id, let k = items.firstIndex(where: { $0.id == first }) {
            older = items[..<k].filter { !waits($0) }
        } else {
            hasMore = s.hasMore
        }
        items = older + s.items.map(hold) + local
        run = s.run
        connectors = s.connectors
        reminders = s.reminders
        activities = s.activities
        memories = s.memories
        grants = s.grants
        persona = s.persona
        prefs = s.prefs
        ai = s.ai
        browser = s.browser
        demo = s.demo
        version = s.version
        ready = true
        LocalNotifications.schedule(reminders)
    }

    private func apply(_ e: ServerEvent.Body) {
        switch e {
        case let .item(item):
            // 一起变：先动 sending 再动 items 的话，界面有时会先不带动画地画一遍
            withAnimation(Motion.arrive) {
                settle(item)
                if let i = items.lastIndex(where: { $0.id == item.id }) {
                    items[i] = hold(item)
                } else if !hasMore || item.at >= items.first?.at ?? 0 {
                    // 很久以前的卡片有了变化：没翻到那里就不用管，不能当成新的接在最后
                    if let old = leaving, case .browser? = item.card {
                        leaving = nil
                        moved[item.id] = old
                        items.removeAll { $0.id == old }
                    }
                    items.append(item)
                }
            }
        case let .delta(id, text):
            guard let i = items.lastIndex(where: { $0.id == id }) else { return }
            items[i].text = items[i].body + text
        case let .itemRemoved(id):
            if browserCard(id)?.isOver == false { leave(id) } else { remove(id) }
        case let .run(r): withAnimation(Motion.morph) { run = r }
        case let .connector(c): withAnimation(Motion.morph) { connectors.upsert(c) }
        case let .connectorRemoved(id): connectors.removeAll { $0.id == id }
        case let .reminder(r):
            withAnimation(Motion.morph) { reminders.upsert(r) }
            LocalNotifications.schedule(reminders)
        case let .reminderRemoved(id):
            withAnimation(Motion.morph) { reminders.removeAll { $0.id == id } }
            LocalNotifications.schedule(reminders)
        case let .activity(a): activities.insert(a, at: 0)
        case let .memory(m): withAnimation(Motion.morph) { memories.upsert(m) }
        case let .memoryRemoved(id): withAnimation(Motion.morph) { memories.removeAll { $0.id == id } }
        case let .grants(g): grants = g
        case let .persona(p): withAnimation(Motion.morph) { persona = p }
        case let .prefs(p): prefs = p
        case let .ai(a): ai = a
        case let .browser(b): withAnimation(Motion.morph) { browser = b }
        case let .demo(d): demo = d
        case let .notify(title, body, id):
            Task {
                // 到点的提醒，系统通知自己会弹
                if title == "提醒", await LocalNotifications.allowed { return }
                notice = Toast(text: "\(title)：\(body)", item: id)
            }
        case .reset, .unknown: break
        }
    }

    /// 刚拿掉的浏览器卡片
    private var leaving: Item.ID?

    /// 要你动手时，卡片会挪到最下面：服务器先拿掉旧的，马上再来一张新的。等一下它，好当成同一张挪过去
    private func leave(_ id: Item.ID) {
        leaving = id
        Task {
            try? await Task.sleep(for: .milliseconds(400))
            guard leaving == id else { return }
            leaving = nil
            remove(id)
        }
    }

    private func remove(_ id: Item.ID) {
        withAnimation(Motion.arrive) { items.removeAll { $0.id == id } }
    }

    // MARK: - 对话

    /// 发消息。先显示，再上传。fromReply 表示点的是建议回答
    func send(_ text: String, files: [Draft] = [], fromReply: Bool = false) {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty || !files.isEmpty else { return }
        let id = "u" + UUID().uuidString.lowercased().replacingOccurrences(of: "-", with: "").prefix(16)
        let item = Item(id: id, at: Date.now.ms, kind: .user, text: text)
        drafts[id] = Message(text: text, files: files, fromReply: fromReply)
        if !files.isEmpty { localFiles[id] = files }
        if !isPreview {
            Outbox.keep(.init(id: id, at: item.at, text: text, fromReply: fromReply, files: files.map { .init(name: $0.name, mime: $0.mime) }), files.map(\.data))
        }
        withAnimation(Motion.send) { items.append(item) }
        deliver(id)
    }

    /// 服务器还没收下的
    private var drafts: [Item.ID: Message] = [:]
    /// 前一条还没到，后一条就等着：话要按你说的先后到，不然它会先答后一句
    private var lastPost: Task<Void, Never>?

    /// 服务器已经收下这一条。没有变化就不碰：Set.remove 就算里面没有，也会让界面重画
    private func arrived(_ id: Item.ID) {
        if sending.contains(id) { sending.remove(id) }
        if unsent.contains(id) { unsent.remove(id) }
        if drafts.removeValue(forKey: id) != nil { Outbox.drop(id) }
    }

    /// 服务器给出了这一条，附件也有地址了。图就在手里，不用再下载一遍
    private func settle(_ item: Item) {
        arrived(item.id)
        guard let local = localFiles[item.id] else { return }
        for (f, d) in zip(item.files ?? [], local) where f.isImage && d.isImage {
            if let image = UIImage(data: d.data) { Self.images.setObject(image, forKey: f.url as NSString) }
        }
        localFiles[item.id] = nil
    }

    private func deliver(_ id: Item.ID) {
        guard !isPreview, let m = drafts[id] else { return }
        sending.insert(id)
        if unsent.contains(id) { unsent.remove(id) }
        let before = lastPost
        lastPost = Task {
            let linger = Linger()
            defer { linger.end() }
            var ids: [String] = []
            var problem: Error?
            do {
                for f in m.files {
                    guard let api else { throw APIError.offline }
                    let d = try await api.upload(f.data, name: f.name, mime: f.mime, to: "/v1/files?name=\(f.name.urlQuery)&mime=\(f.mime.urlQuery)")
                    ids.append(try JSONDecoder().decode(FileRef.self, from: d).id)
                }
            } catch { problem = error }
            await before?.value
            // 等的时候换了服务器，或者被你删掉了
            guard sending.contains(id) else { return }
            do {
                if let problem { throw problem }
                guard let api else { throw APIError.offline }
                try await api.call("POST", "/v1/messages", ["id": id, "text": m.text, "files": ids, "fromReply": m.fromReply])
                withAnimation(Motion.arrive) { arrived(id) }
            } catch {
                // 已经不在 sending 里，就是服务器收下了，只是回执没到
                guard sending.contains(id) else { return }
                if (error as? APIError)?.isRefusal == true {
                    // 原样再发一次还是不收，放回输入框让你改
                    discard(id)
                    returned = m
                } else {
                    sending.remove(id)
                    unsent.insert(id)
                }
                show(error)
            }
        }
    }

    /// 重发没发出去的消息。服务器会把它算成最新的一条，这里也挪到最后
    func resend(_ id: Item.ID) {
        if let i = items.firstIndex(where: { $0.id == id }), i != items.count - 1 {
            withAnimation(Motion.send) {
                var item = items.remove(at: i)
                item.at = Date.now.ms
                items.append(item)
            }
        }
        deliver(id)
    }

    /// 没发出去的，不要了
    func discard(_ id: Item.ID) {
        withAnimation(Motion.arrive) {
            items.removeAll { $0.id == id }
            arrived(id)
            localFiles[id] = nil
        }
    }

    func stopRun() { fire("POST", "/v1/run/stop") }
    func retry(_ id: Item.ID) { fire("POST", "/v1/items/\(id)/retry") }

    /// 一张卡片上点了、服务器还没做完的。一件一件来，连着点几下也不会乱
    private struct Doing {
        /// 第一件已经发出去了
        var queue: [CardAction]
        /// 服务器最后给的样子，没做成就退回去
        var real: Card?
        var failed: @MainActor () -> Void
    }
    private var doing: [Item.ID: Doing] = [:]

    /// failed：没做成的时候调用，按钮好放开让你再点
    func act(_ id: Item.ID, _ action: CardAction, failed: @escaping @MainActor () -> Void = {}) {
        let real = item(id)?.card
        // 数量和开关先在本地变，不等服务器
        if action.tunes != nil, let i = items.firstIndex(where: { $0.id == id }) {
            withAnimation(Motion.tap) { items[i].card = real?.after(action) }
        }
        guard !isPreview else { return }
        if action.tunes == nil { acting.insert(id) }
        guard var d = doing[id] else {
            doing[id] = Doing(queue: [action], real: real, failed: failed)
            Task { await work(id) }
            return
        }
        // 同一样东西连着改，还没发的只留最后一次
        if let what = action.tunes, let old = d.queue.lastIndex(where: { $0.tunes == what }), old > 0 { d.queue.remove(at: old) }
        d.queue.append(action)
        d.failed = failed
        doing[id] = d
    }

    private func work(_ id: Item.ID) async {
        while let next = doing[id]?.queue.first {
            do {
                guard let api else { throw APIError.offline }
                try await api.call("POST", "/v1/items/\(id)/action", next.json)
                // 等的时候换了服务器
                guard doing[id] != nil else { return }
                doing[id]?.queue.removeFirst()
            } catch {
                guard let d = doing.removeValue(forKey: id) else { return }
                withAnimation(Motion.morph) {
                    if let i = items.firstIndex(where: { $0.id == id }) { items[i].card = d.real }
                    acting.remove(id)
                    d.failed()
                }
                return show(error)
            }
        }
        doing[id] = nil
        if acting.contains(id) { acting.remove(id) }
    }

    /// 服务器给的是点到一半时的样子：把还没做完的再加上去，数字才不会往回跳
    private func hold(_ item: Item) -> Item {
        guard let d = doing[item.id] else { return item }
        doing[item.id]?.real = item.card
        var item = item
        for a in d.queue { item.card = item.card?.after(a) }
        return item
    }

    func loadOlder() async {
        guard hasMore, let first = items.first, let api else { return }
        let from = server
        guard let page = try? await api.get(ItemPage.self, "/v1/items?before=\(first.id)"), server == from else { return }
        items.insert(contentsOf: page.items.filter { n in !items.contains { $0.id == n.id } }, at: 0)
        hasMore = page.hasMore
    }

    // MARK: - 连接器

    /// 没连上的原因
    struct ConnectProblem: Equatable {
        var text: String
        /// 哪一格填错了
        var field: String?
    }

    /// 开始连接。需要登录时会打开对方官方的登录页。返回 nil 表示成功或已在进行
    func connect(_ id: String, granted: [String], fields: [String: String] = [:]) async -> ConnectProblem? {
        guard let api, let c = connector(id) else { return .init(text: APIError.offline.message) }
        // 加权限时服务一直是「已连接」，所以要看「什么时候连上的」变没变
        let before = c.status == .on ? c.since : nil
        func linked() -> Bool { connector(id).map { $0.status == .on && (before == nil || $0.since != before) } ?? false }
        let session = LoginSession()
        do {
            var body: [String: Any] = ["granted": granted, "fields": fields]
            if c.usesLoginPage {
                login = session
                if let base = try? await session.listen() { body["redirectBase"] = base }
            }
            // 有的服务要一分钟才连好
            let r = try await api.send(ConnectResult.self, "POST", "/v1/connectors/\(id)/connect", body, wait: 120)
            guard r.ok else {
                session.close()
                return .init(text: r.error ?? "没有连上，再试一次。", field: r.field)
            }
            guard let s = r.authUrl, let url = URL(string: s) else {
                session.close()
                return nil
            }
            let result = await session.open(url, trusted: server?.url.host() == url.host())
            switch result {
            case let .callback(query):
                try await api.call("POST", "/v1/oauth/complete", ["query": query], wait: 120)
                return nil
            case .finished, .cancelled:
                // 可能已经在服务器那边完成，等它说一声
                for _ in 0..<10 where !linked() { try? await Task.sleep(for: .milliseconds(200)) }
                if linked() { return nil }
                let why = connector(id)?.error
                _ = try? await api.call("POST", "/v1/connectors/\(id)/cancel")
                return .init(text: why ?? (result == .cancelled ? "登录页关掉了，还没有连上。" : "没有连上，再试一次。"))
            }
        } catch {
            session.close()
            // 回执没到，其实已经连上了
            if linked() { return nil }
            // 断网时不知道服务器走到哪了，让它别等着。对方拒绝的，服务器自己已经收好了
            if [APIError.offline.code, APIError.slow.code].contains((error as? APIError)?.code) { _ = try? await api.call("POST", "/v1/connectors/\(id)/cancel") }
            return .init(text: (error as? APIError)?.message ?? "没有连上，再试一次。")
        }
    }

    func disconnect(_ id: String) { fire("POST", "/v1/connectors/\(id)/disconnect") }
    /// 返回 false 就是没改成，开关要拨回去
    func updateConnector(_ id: String, granted: [String]? = nil, ask: String? = nil, events: Bool? = nil) async -> Bool {
        var b: [String: Any] = [:]
        if let granted { b["granted"] = granted }
        if let ask { b["ask"] = ask }
        if let events { b["events"] = events }
        return await request("PATCH", "/v1/connectors/\(id)", b)
    }

    /// 添加自己的 MCP 服务，成功返回新的连接器 id
    func addService(name: String, url: String, token: String) async throws -> String {
        guard let api else { throw APIError.offline }
        var b: [String: Any] = ["name": name, "url": url]
        if !token.isEmpty { b["token"] = token }
        return try await api.send(Connector.self, "POST", "/v1/connectors", b).id
    }

    func removeService(_ id: String) { fire("DELETE", "/v1/connectors/\(id)") }

    // MARK: - 它的浏览器

    /// 实时画面。side 是屏幕的长边，服务器按它定清晰度，横过来也够清楚
    func liveRequest(side: CGFloat, scale: CGFloat) -> URLRequest? {
        var r = api?.request("GET", "/v1/browser/live?w=\(Int(side))&h=\(Int(side))&dpr=\(scale)")
        // 没有新画面时，服务器每 10 秒也会说一声
        r?.timeoutInterval = 25
        return r
    }

    /// 接管或者交还。size 是手机上能用的大小，网页就排成这么大
    func control(user: Bool, size: CGSize, scale: CGFloat) async throws -> BrowserState {
        guard let api else { throw APIError.offline }
        var b: [String: Any] = ["to": user ? "user" : "agent"]
        if user, size.width > 0 {
            b["w"] = Double(size.width)
            b["h"] = Double(size.height)
            b["dpr"] = Double(scale)
            b["phone"] = true
        }
        return try await api.send(BrowserState.self, "POST", "/v1/browser/control", b)
    }

    func play(_ events: [LiveEvent]) async throws {
        guard let api else { throw APIError.offline }
        try await api.call("POST", "/v1/browser/input", ["events": events.map(\.json)])
    }

    /// 不看画面也能还给它
    func giveBack() { fire("POST", "/v1/browser/control", ["to": "agent"]) }
    func closeBrowser() { fire("POST", "/v1/browser/close") }
    /// 退出所有网站的登录
    func forgetSites() async -> Bool { await request("POST", "/v1/browser/forget") }

    // MARK: - 提醒、记忆、权限

    func addReminder(text: String, at: Date, repeats: Reminder.Repeat?) {
        var b: [String: Any] = ["text": text, "at": at.ms]
        if let repeats { b["repeat"] = repeats.rawValue }
        fire("POST", "/v1/reminders", b)
    }

    func updateReminder(_ id: String, text: String? = nil, at: Date? = nil, repeats: Reminder.Repeat?? = nil, paused: Bool? = nil) {
        var b: [String: Any] = [:]
        if let text { b["text"] = text }
        if let at { b["at"] = at.ms }
        if let repeats { b["repeat"] = repeats?.rawValue ?? NSNull() }
        if let paused { b["paused"] = paused }
        fire("PATCH", "/v1/reminders/\(id)", b)
    }

    func deleteReminder(_ id: String) { fire("DELETE", "/v1/reminders/\(id)") }
    func addMemory(_ text: String) { fire("POST", "/v1/memories", ["text": text]) }
    func updateMemory(_ id: String, _ text: String) { fire("PATCH", "/v1/memories/\(id)", ["text": text]) }
    func deleteMemory(_ id: String) { fire("DELETE", "/v1/memories/\(id)") }
    func revokeGrant(_ key: String) { fire("DELETE", "/v1/grants/\(key.urlQuery)") }

    // MARK: - 设置

    func updatePersona(name: String? = nil, tone: String? = nil, callMe: String? = nil) {
        var b: [String: Any] = [:]
        if let name { b["name"] = name }
        if let tone { b["tone"] = tone }
        if let callMe { b["callMe"] = callMe }
        fire("PATCH", "/v1/persona", b)
    }

    /// nil 表示用回默认头像
    func setAvatar(_ image: UIImage?) {
        guard let image else { return fire("DELETE", "/v1/persona/avatar") }
        guard let d = image.squared(to: 512).jpegData(compressionQuality: 0.88), let api else { return }
        Task { do { _ = try await api.upload(d, name: "avatar.jpg", mime: "image/jpeg", to: "/v1/persona/avatar") } catch { show(error) } }
    }

    /// 配对过的设备
    func devices() async throws -> [Device] {
        struct Reply: Decodable { var devices: [Device] }
        guard let api else { return [] }
        return try await api.get(Reply.self, "/v1/devices").devices
    }

    /// 取消配对，那台设备马上就进不来了
    func removeDevice(_ id: String) async -> Bool {
        await request("DELETE", "/v1/devices/\(id)")
    }

    /// 返回 false 就是没改成，开关要拨回去
    func updatePrefs(_ change: [String: Any]) async -> Bool { await request("PATCH", "/v1/prefs", change) }
    func setDemo(_ on: Bool) { fire("POST", "/v1/demo", ["on": on]) }
    func clearChat() { fire("POST", "/v1/reset") }

    func saveAI(preset: String, model: String, baseUrl: String, apiKey: String?, effort: String) async throws {
        guard let api else { throw APIError.offline }
        ai = try await api.send(AiState.self, "PUT", "/v1/ai", Self.aiBody(preset, model, baseUrl, apiKey, effort))
    }

    func testAI(preset: String, model: String, baseUrl: String, apiKey: String?, effort: String) async throws -> AiTestResult {
        guard let api else { throw APIError.offline }
        return try await api.send(AiTestResult.self, "POST", "/v1/ai/test", Self.aiBody(preset, model, baseUrl, apiKey, effort), wait: API.patience)
    }

    func listModels(preset: String, baseUrl: String, apiKey: String?) async throws -> [String] {
        struct Reply: Decodable { var models: [String] }
        guard let api else { throw APIError.offline }
        return try await api.send(Reply.self, "POST", "/v1/ai/models", Self.aiBody(preset, "", baseUrl, apiKey, "low")).models
    }

    private static func aiBody(_ preset: String, _ model: String, _ baseUrl: String, _ key: String?, _ effort: String) -> [String: Any] {
        var b: [String: Any] = ["preset": preset, "model": model, "baseUrl": baseUrl, "effort": effort]
        if let key, !key.isEmpty { b["apiKey"] = key }
        return b
    }

    // MARK: - 内部

    private func fire(_ method: String, _ path: String, _ body: [String: Any]? = nil) {
        Task { _ = await request(method, path, body) }
    }

    private func request(_ method: String, _ path: String, _ body: [String: Any]? = nil) async -> Bool {
        guard !isPreview else { return true }
        do {
            guard let api else { throw APIError.offline }
            try await api.call(method, path, body)
            return true
        } catch {
            show(error)
            return false
        }
    }

    func show(_ error: Error) {
        if error is CancellationError { return }
        toast = Toast(text: (error as? APIError)?.message ?? "没有成功，再试一次。", isError: true)
    }

    #if DEBUG
    /// 预览用的假数据，内容来自 shared/fixtures/state.json
    static var preview: AgentStore {
        let s = AgentStore(preview: true)
        if let u = Bundle.main.url(forResource: "state", withExtension: "json"), let d = try? Data(contentsOf: u),
            let state = try? JSONDecoder().decode(AgentState.self, from: d)
        {
            s.apply(state)
            s.link = .online
        }
        return s
    }

    /// 样例里没有网页小图，画一张。填验证码的那张留着不给，看看没有图的样子
    private func drawSamples() {
        let path = "sample-page"
        guard cachedImage(path) == nil, let page = SamplePage(wide: true).image(CGSize(width: 1280, height: 800)) else { return }
        Self.images.setObject(page, forKey: path as NSString)
        for i in items.indices {
            guard case .browser(var c)? = items[i].card, c.block?.kind != .code else { continue }
            c.shot = path
            items[i].card = .browser(c)
        }
    }
    #endif
}

/// 弹簧参数，和 shared/DESIGN.md 第 4 节一致
enum Motion {
    /// 和系统键盘升起的速度一致
    static let keyboard = Animation.interpolatingSpring(mass: 3, stiffness: 1000, damping: 500, initialVelocity: 0)
    static let reply = Animation.spring(duration: 0.45, bounce: 0.18)
    static let menu = Animation.spring(duration: 0.42, bounce: 0.2)
    static let send = Animation.spring(duration: 0.4, bounce: 0.15)
    static let arrive = Animation.spring(duration: 0.35, bounce: 0.12)
    static let morph = Animation.spring(duration: 0.35, bounce: 0.1)
    static let tap = Animation.spring(duration: 0.25, bounce: 0.1)
    static let calm = Animation.easeInOut(duration: 0.2)
}

extension Array where Element: Identifiable {
    mutating func upsert(_ e: Element) {
        if let i = lastIndex(where: { $0.id == e.id }) { self[i] = e } else { append(e) }
    }
}

extension Card {
    /// 点了以后马上能看出来的变化：数量和开关
    func after(_ action: CardAction) -> Card {
        switch (self, action) {
        case (.basket(var b), .qty(let line, let qty)):
            if let k = b.items.firstIndex(where: { $0.id == line }) { b.items[k].qty = max(0, min(99, qty)) }
            return .basket(b)
        case (.call(var c), .share(let id, let on)):
            if let k = c.shares.firstIndex(where: { $0.id == id }) { c.shares[k].on = on }
            return .call(c)
        default: return self
        }
    }
}

extension CardAction {
    /// 调的是哪一行的数量、哪一个开关。别的动作没有
    var tunes: String? {
        switch self {
        case let .qty(id, _): "qty-\(id)"
        case let .share(id, _): "share-\(id)"
        default: nil
        }
    }
}

/// 切到后台以后，系统再多给一点时间，把正在发的发完
@MainActor
private final class Linger {
    private var id = UIBackgroundTaskIdentifier.invalid

    init() {
        id = UIApplication.shared.beginBackgroundTask { [weak self] in
            MainActor.assumeIsolated { self?.end() }
        }
    }

    func end() {
        guard id != .invalid else { return }
        UIApplication.shared.endBackgroundTask(id)
        id = .invalid
    }
}

extension String {
    var urlQuery: String { addingPercentEncoding(withAllowedCharacters: .alphanumerics.union(.init(charactersIn: "-._~"))) ?? self }
}

extension UIImage {
    /// 居中裁成正方形并缩小
    func squared(to side: CGFloat) -> UIImage {
        let f = UIGraphicsImageRendererFormat()
        f.scale = 1
        return UIGraphicsImageRenderer(size: CGSize(width: side, height: side), format: f).image { _ in
            let k = side / min(size.width, size.height)
            let w = size.width * k, h = size.height * k
            draw(in: CGRect(x: (side - w) / 2, y: (side - h) / 2, width: w, height: h))
        }
    }
}
