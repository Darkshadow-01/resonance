import SwiftUI
import UIKit

struct MiniPlayerBar: View {
    let playback: CoreClient.PlaybackState
    let onExpand: () -> Void

    var body: some View {
        Button(action: onExpand) {
            HStack(spacing: 12) {
                RoundedRectangle(cornerRadius: 8)
                    .fill(Color.accentColor.opacity(0.25))
                    .frame(width: 44, height: 44)
                VStack(alignment: .leading, spacing: 2) {
                    Text(playback.title ?? "Not Playing")
                        .font(.subheadline.weight(.semibold))
                        .lineLimit(1)
                    Text(playback.artist ?? "Resonance")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }
                Spacer()
                Image(systemName: playback.isPlaying ? "pause.fill" : "play.fill")
                    .font(.body.weight(.semibold))
            }
            .padding(10)
            .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 16))
        }
        .buttonStyle(.plain)
    }
}

struct PlayerFeatureView: View {
    @Environment(CoreClient.self) private var core
    @State private var showLyrics = false
    @State private var draggingMs: Double?

    var body: some View {
        VStack(spacing: 24) {
            RoundedRectangle(cornerRadius: 20)
                .fill(Color.secondary.opacity(0.18))
                .aspectRatio(1, contentMode: .fit)
                .padding(.horizontal, 12)

            VStack(spacing: 4) {
                Text(core.playback.title ?? "Ready")
                    .font(.title3.weight(.semibold))
                Text(core.playback.artist ?? "Connect a server or open offline tracks")
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                if let path = core.playback.signalSummary {
                    Text(path)
                        .font(.caption2.monospaced())
                        .foregroundStyle(.secondary)
                }
            }

            // Debounced scrubber: UI animates locally at 120 Hz; commit only on release.
            Slider(
                value: Binding(
                    get: { draggingMs ?? Double(core.playheadMs) },
                    set: { draggingMs = $0 }
                ),
                in: 0...max(1, Double(core.playback.durationMs)),
                onEditingChanged: { editing in
                    if !editing, let committed = draggingMs {
                        UIImpactFeedbackGenerator(style: .light).impactOccurred()
                        core.commitSeek(ms: UInt64(committed))
                        draggingMs = nil
                    }
                }
            )
            .padding(.horizontal)

            HStack(spacing: 40) {
                Button { /* TODO: previous */ } label: {
                    Image(systemName: "backward.fill").font(.title2)
                }
                Button {
                    UIImpactFeedbackGenerator(style: .medium).impactOccurred()
                    core.playback.isPlaying ? core.pause() : core.play()
                } label: {
                    Image(systemName: core.playback.isPlaying ? "pause.circle.fill" : "play.circle.fill")
                        .font(.system(size: 60))
                }
                Button { /* TODO: next */ } label: {
                    Image(systemName: "forward.fill").font(.title2)
                }
            }

            Toggle("Synced Lyrics", isOn: $showLyrics)
                .padding(.horizontal)
        }
        .padding(.vertical, 24)
    }
}
