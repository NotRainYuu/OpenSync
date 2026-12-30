import Foundation

/// 还没送到服务器的消息，在手机里也存一份：App 被系统关掉、手机没电都不会丢。送到了就删
enum Outbox {
    struct Letter: Codable, Sendable {
        struct Part: Codable, Sendable {
            var name: String
            var mime: String
        }
        var id: String
        var at: Millis
        var text: String
        var fromReply: Bool
        var files: [Part]
    }

    /// 存和删按先后一件一件来，不会刚存完的又被晚到的「存」写回去
    private static let queue = DispatchQueue(label: "agent.outbox")
    private static let folder = URL.applicationSupportDirectory.appending(path: "outbox")

    static func keep(_ l: Letter, _ data: [Data]) {
        queue.async {
            let dir = folder.appending(path: l.id)
            do {
                try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
                for (i, d) in data.enumerated() { try d.write(to: dir.appending(path: "\(i)")) }
                // 最后写这个：有它才算存全了
                try JSONEncoder().encode(l).write(to: dir.appending(path: "letter"), options: .atomic)
            } catch { try? FileManager.default.removeItem(at: dir) }
        }
    }

    static func drop(_ id: String) { queue.async { try? FileManager.default.removeItem(at: folder.appending(path: id)) } }
    static func clear() { queue.async { try? FileManager.default.removeItem(at: folder) } }

    /// 上次没送到的，按时间排好
    static func load() -> [(letter: Letter, data: [Data])] {
        queue.sync {
            let dirs = (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)) ?? []
            return dirs.compactMap { dir -> (letter: Letter, data: [Data])? in
                guard let d = try? Data(contentsOf: dir.appending(path: "letter")), let l = try? JSONDecoder().decode(Letter.self, from: d) else { return nil }
                let data = l.files.indices.compactMap { try? Data(contentsOf: dir.appending(path: "\($0)"), options: .mappedIfSafe) }
                return data.count == l.files.count ? (letter: l, data: data) : nil
            }
            .sorted { $0.letter.at < $1.letter.at }
        }
    }
}
