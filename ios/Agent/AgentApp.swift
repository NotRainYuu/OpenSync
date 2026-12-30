import SwiftUI

@main
struct AgentApp: App {
    @State private var store = AgentApp.makeStore()
    @Environment(\.scenePhase) private var phase

    init() { LocalNotifications.ringInFront() }

    var body: some Scene {
        WindowGroup {
            RootView()
                .environment(store)
                .onChange(of: phase, initial: true) { _, p in
                    if p == .active { store.start() } else if p == .background { store.stop() }
                }
        }
    }

    private static func makeStore() -> AgentStore {
        #if DEBUG
        // 启动参数 -preview YES：不联网，用 Preview/state.json 里的样例
        if UserDefaults.standard.bool(forKey: "preview") { return .preview }
        #endif
        return AgentStore()
    }
}
