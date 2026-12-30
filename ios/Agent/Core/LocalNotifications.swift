import UserNotifications

/// 把提醒排进系统通知，这样 App 关着、断网时也会准时响。
///
/// 不用苹果的远程推送，因为那要付费的开发者账号。邮件这类临时发生的事由服务器通过 Telegram 或 Bark 发到手机。
enum LocalNotifications {
    /// 没问过才问。这一次刚刚允许的，返回 true
    static func ask() async -> Bool {
        let c = UNUserNotificationCenter.current()
        guard await c.notificationSettings().authorizationStatus == .notDetermined else { return false }
        return (try? await c.requestAuthorization(options: [.alert, .sound, .badge])) ?? false
    }

    static var allowed: Bool {
        get async { await UNUserNotificationCenter.current().notificationSettings().authorizationStatus == .authorized }
    }

    /// App 开着的时候也照样弹、照样响。系统平时会把它吞掉
    static func ringInFront() { UNUserNotificationCenter.current().delegate = Front.shared }

    private final class Front: NSObject, UNUserNotificationCenterDelegate, Sendable {
        static let shared = Front()
        nonisolated func userNotificationCenter(
            _ center: UNUserNotificationCenter, willPresent notification: UNNotification, withCompletionHandler done: @escaping (UNNotificationPresentationOptions) -> Void
        ) { done([.banner, .list, .sound]) }
    }

    private struct Plan {
        var id: String
        var next: Date
        var content: UNNotificationContent
        var when: DateComponents
        var repeats = false
    }

    static func schedule(_ reminders: [Reminder]) {
        let c = UNUserNotificationCenter.current()
        c.removeAllPendingNotificationRequests()
        let plans = reminders.filter { !$0.isDone && !$0.isPaused && ($0.kind == .time || $0.kind == .task) }.flatMap { plan($0, now: .now) }
        // 系统最多同时排 64 个，先排最近的
        for p in plans.sorted(by: { $0.next < $1.next }).prefix(64) {
            c.add(.init(identifier: p.id, content: p.content, trigger: UNCalendarNotificationTrigger(dateMatching: p.when, repeats: p.repeats)))
        }
    }

    /// 能交给系统一直重复的就交给系统，很久不开 App 也会响。
    /// 系统不认「从哪天开始」，也会跳过没有 31 号的月份，这两种改成一次一次地排
    private static func plan(_ r: Reminder, now: Date) -> [Plan] {
        let cal = Calendar.current
        let content = UNMutableNotificationContent()
        content.body = r.kind == .task ? "到时间了：\(r.text)" : r.text
        content.sound = .default

        let rules: [DateComponents] =
            switch r.repeat {
            case nil: []
            case .daily: [cal.dateComponents([.hour, .minute], from: r.date)]
            case .weekly: [cal.dateComponents([.weekday, .hour, .minute], from: r.date)]
            case .monthly: (r.day ?? cal.component(.day, from: r.date)) > 28 ? [] : [cal.dateComponents([.day, .hour, .minute], from: r.date)]
            case .weekdays:
                (2...6).map { day in
                    var d = cal.dateComponents([.hour, .minute], from: r.date)
                    d.weekday = day
                    return d
                }
            }
        let forever = rules.enumerated().compactMap { n, d in
            cal.nextDate(after: now, matching: d, matchingPolicy: .nextTime).map { Plan(id: "\(r.id)-\(n)", next: $0, content: content, when: d, repeats: true) }
        }
        if let first = forever.map(\.next).min(), r.date <= now || abs(first.timeIntervalSince(r.date)) < 60 { return forever }

        return days(r, cal).filter { $0 > now }.map {
            var when = cal.dateComponents([.year, .month, .day, .hour, .minute, .second], from: $0)
            // 只响一次的说的是那一刻，飞到别的时区也不变。重复的跟着当地的钟走
            if r.repeat == nil { when.timeZone = cal.timeZone }
            return Plan(id: "\(r.id)-\(Int($0.timeIntervalSince1970))", next: $0, content: content, when: when)
        }
    }

    /// 从下一次开始，往后的一些日子。每次同步都会重新排，所以不用排很远
    private static func days(_ r: Reminder, _ cal: Calendar) -> [Date] {
        func every(_ unit: Calendar.Component, _ n: Int) -> [Date] { (0..<n).compactMap { cal.date(byAdding: unit, value: $0, to: r.date) } }
        switch r.repeat {
        case nil: return [r.date]
        case .daily: return every(.day, 14)
        case .weekdays: return every(.day, 21).filter { (2...6).contains(cal.component(.weekday, from: $0)) }
        case .weekly: return every(.weekOfYear, 8)
        case .monthly:
            let day = r.day ?? cal.component(.day, from: r.date)
            var first = cal.dateComponents([.year, .month, .hour, .minute], from: r.date)
            first.day = 1
            guard let start = cal.date(from: first) else { return [r.date] }
            return (0..<12).compactMap { n in
                guard let month = cal.date(byAdding: .month, value: n, to: start), let long = cal.range(of: .day, in: .month, for: month)?.count else { return nil }
                return cal.date(byAdding: .day, value: min(day, long) - 1, to: month)
            }
        }
    }
}
