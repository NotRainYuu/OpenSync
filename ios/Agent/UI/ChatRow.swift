import SwiftUI

/// 对话里要显示的一行。从 store 的数据算出来，算完就不变，方便只重画变了的那一行
struct ChatRow: Identifiable, Equatable {
    enum Face: Equatable {
        case mine(Item)
        case text(Item)
        case card(Item, Card)
        /// 三个点
        case dots
        /// 还没接 AI
        case setup
    }
    enum Delivery { case sent, sending, unsent }

    var id: String
    var face: Face
    /// 隔得久了，上面写一下时间
    var time: String?
    var gap: CGFloat = 0
    /// 和上面、下面一条是同一方，相接的角收小
    var above = false
    var below = false
    var replies: [String] = []
    /// 从哪一条建议回答飞过来的
    var flight: String?
    var delivery = Delivery.sent
    /// 带了几个还没传完的附件
    var attached = 0

    var mine: Bool { if case .mine = face { true } else { false } }

    @MainActor
    static func build(_ store: AgentStore, _ shell: Shell, from start: Int) -> [ChatRow] {
        var rows: [ChatRow] = []
        var last: Item?
        let replies = store.activeReplies
        // 挪到下面去的浏览器卡片还算原来那一行，别的行不能再用它的名字
        let kept = Set(store.moved.values.compactMap { shell.browserRows[$0] })

        for item in store.items[min(start, store.items.count)...] {
            let face: Face
            switch (item.kind, item.card) {
            case (_, .unknown?): continue
            case (.card, nil): continue
            case (.user, _): face = .mine(item)
            case let (_, card?): face = .card(item, card)
            default: face = .text(item)
            }
            var r = ChatRow(id: item.id, face: face)
            if let last {
                // 三个点出现过的位置：同一个气泡接着用
                if !r.mine, shell.typedAfter.contains(last.id), !kept.contains("live-\(last.id)") { r.id = "live-\(last.id)" }
                if item.at - last.at > 3_600_000 { r.time = stamp(item.at) }
            } else {
                r.time = stamp(item.at)
            }
            if case .browser? = item.card {
                if let was = store.moved[item.id], let row = shell.browserRows[was] { r.id = row }
                shell.browserRows[item.id] = r.id
            }
            if r.mine {
                r.delivery = store.unsent.contains(item.id) ? .unsent : store.sending.contains(item.id) ? .sending : .sent
                r.attached = store.localFiles[item.id]?.count ?? 0
                if let f = shell.flight, f.text == item.body, f.after == last?.id { r.flight = f.key }
            } else if let replies, replies.itemID == item.id {
                r.replies = replies.texts
            }
            rows.append(r)
            last = item
        }

        if !store.ai.configured, !store.demo {
            rows.append(ChatRow(id: "setup", face: .setup))
        } else if let last, showsDots(store.run, last) {
            shell.typedAfter.insert(last.id)
            rows.append(ChatRow(id: "live-\(last.id)", face: .dots))
        }

        for i in rows.indices.dropFirst() {
            let joined = rows[i].mine == rows[i - 1].mine && rows[i].time == nil
            rows[i].gap = joined ? 4 : 16
            rows[i].above = joined
            rows[i - 1].below = joined
        }
        return rows
    }

    /// 在忙、而且最后一条里看不出它在忙的时候，才显示三个点
    private static func showsDots(_ run: RunState, _ last: Item) -> Bool {
        guard run.isBusy else { return false }
        if last.isStreaming { return false }
        switch last.card {
        case let .progress(p)?: return p.done
        case let .browser(b)?: return b.status != .working
        case nil: return last.isMine || run.state != .writing
        default: return true
        }
    }

    private static func stamp(_ at: Millis) -> String { Fmt.dayAndClock(Date(ms: at)) }

    /// 出现和消失的样子。calm 是「减弱动态效果」：只淡入淡出，不移动也不缩放
    func transition(_ calm: Bool) -> AnyTransition {
        if calm { return .opacity }
        if flight != nil {
            // 位置由 matchedGeometryEffect 带着走，这里只管快速显出来
            return .asymmetric(insertion: .opacity.animation(.easeOut(duration: 0.1)), removal: .opacity)
        }
        if mine {
            return .asymmetric(
                insertion: .offset(y: 28).combined(with: .scale(scale: 0.96, anchor: .bottomTrailing)).combined(with: .opacity), removal: .opacity)
        }
        return .asymmetric(insertion: .scale(scale: 0.94, anchor: .bottomLeading).combined(with: .opacity), removal: .opacity)
    }
}
