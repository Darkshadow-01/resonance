import SwiftUI

/// AppShell: Cold-start hydrates cached snapshot first (<120 ms TTFM).
/// Network checks, delta sync, and continuity WebSocket start only after first frame.
@main
struct ResonanceApp: App {
    @State private var core = CoreClient()
    @State private var audioHost: AudioEngineHost
    @State private var platform = PlatformServices()
    @Environment(\.scenePhase) private var scenePhase

    init() {
        let client = CoreClient()
        _core = State(initialValue: client)
        _audioHost = State(initialValue: AudioEngineHost(core: client))
    }

    var body: some Scene {
        WindowGroup {
            RootShellView()
                .environment(core)
                .environment(audioHost)
                .environment(platform)
                .task {
                    // Hydrate local store first; never block UI on network.
                    core.bootstrapIfNeeded()
                    audioHost.configureSessionAndStart()
                    // Defer network sync & continuity until after initial render.
                    Task.detached(priority: .utility) {
                        await platform.warmNetworkMonitor()
                        // TODO: Kick off delta sync and continuity pull via UniFFI.
                    }
                }
                .onChange(of: scenePhase) { _, phase in
                    if phase == .background {
                        core.setFastMetersActive(false)
                    }
                }
        }
    }
}

private struct RootShellView: View {
    @Environment(CoreClient.self) private var core
    @State private var playerExpanded = false

    var body: some View {
        ZStack(alignment: .bottom) {
            TabView {
                LibraryFeatureView()
                    .tabItem { Label("Library", systemImage: "square.grid.2x2") }
                ContinuityFeatureView()
                    .tabItem { Label("Devices", systemImage: "hifispeaker.2") }
                EqFeatureView()
                    .tabItem { Label("EQ", systemImage: "slider.vertical.3") }
            }

            MiniPlayerBar(playback: core.playback) {
                withAnimation(.spring(response: 0.34, dampingFraction: 0.86)) {
                    playerExpanded = true
                }
            }
            .padding(.horizontal, 12)
            .padding(.bottom, 56)
        }
        .sheet(isPresented: $playerExpanded) {
            PlayerFeatureView()
                .presentationDragIndicator(.visible)
                .onAppear { core.setFastMetersActive(true) }
                .onDisappear { core.setFastMetersActive(false) }
        }
    }
}
