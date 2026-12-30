import Observation
import SwiftUI

/// 数据停下来以后，再通知界面一遍。
/// iOS 26.5 上实测：两次变化挨得很近时（一口气来几条事件、点完按钮回信马上到），SwiftUI 有时漏掉后一次，
/// 要等下一次变化才一起显示，最后那条就一直看不见。漏掉的在这里补上；没漏的内容没变，不会重画出别的样子
@MainActor
final class Recheck {
    private let store: AgentStore
    private var later: Task<Void, Never>?
    /// 刚才那次变化是自己通知的
    private var echo = false

    init(_ store: AgentStore) {
        self.store = store
        watch()
    }

    private func watch() {
        withObservationTracking {
            _ = (store.items, store.run, store.connectors, store.reminders, store.sending, store.unsent, store.acting, store.browser, store.link, store.trouble)
        } onChange: { [weak self] in
            Task { @MainActor in self?.changed() }
        }
    }

    private func changed() {
        watch()
        if echo {
            echo = false
            return
        }
        later?.cancel()
        later = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(60))
            if !Task.isCancelled { self?.again() }
        }
    }

    private func again() {
        echo = true
        withAnimation(Motion.arrive) {
            store.withMutation(keyPath: \.items) {}
            store.withMutation(keyPath: \.run) {}
            store.withMutation(keyPath: \.connectors) {}
            store.withMutation(keyPath: \.reminders) {}
            store.withMutation(keyPath: \.sending) {}
            store.withMutation(keyPath: \.unsent) {}
            store.withMutation(keyPath: \.acting) {}
            store.withMutation(keyPath: \.browser) {}
            store.withMutation(keyPath: \.link) {}
            store.withMutation(keyPath: \.trouble) {}
        }
    }
}
