import SwiftUI

struct ContinuityFeatureView: View {
    var body: some View {
        NavigationStack {
            List {
                Section("This Device") {
                    Label("Active playback output", systemImage: "iphone")
                }
                Section("Other Devices") {
                    // TODO: Bind to `ContinuitySnapshot.active_device` (HLC-reconciled).
                    // Require explicit tap before transferring an actively playing remote queue.
                    Text("No active remote sessions. Configure an optional Continuity Relay or use OpenSubsonic playQueue.")
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                }
            }
            .navigationTitle("Devices")
        }
    }
}
