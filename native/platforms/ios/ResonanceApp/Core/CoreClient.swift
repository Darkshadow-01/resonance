import Foundation
import Observation
import QuartzCore

/// Swift wrapper around UniFFI `ResonanceCore` + Lane 3 atomic C-ABI meters.
/// Mirrors the three isolated state lanes:
///   1. `library` (0-2 Hz)
///   2. `playback` (0-10 Hz)
///   3. `playheadMs` / `peakLeft` / `peakRight` (30-60 Hz ONLY while player visible)
@MainActor
@Observable
final class CoreClient {
    struct LibraryState: Equatable {
        var version: UInt64 = 0
        var albumCount: UInt64 = 0
        var downloadCount: UInt64 = 0
        var syncing: Bool = false
    }

    struct PlaybackState: Equatable {
        var version: UInt64 = 0
        var isPlaying: Bool = false
        var isBuffering: Bool = false
        var title: String?
        var artist: String?
        var album: String?
        var durationMs: UInt64 = 0
        var seekKind: String = "ExactLocal"
        var maxSeekableMs: UInt64 = 0
        var activeEqProfileId: String = "flat"
        var signalSummary: String?
    }

    private(set) var library = LibraryState()
    private(set) var playback = PlaybackState()

    // Lane 3 fast atomic telemetry — zero UniFFI allocations.
    private(set) var playheadMs: UInt64 = 0
    private(set) var bufferedMs: UInt64 = 0
    private(set) var peakLeft: Float = 0
    private(set) var peakRight: Float = 0

    // TODO: Replace opaque placeholder with UniFFI-generated `ResonanceCore`.
    private(set) var audioHandlePtr: UInt64 = 0
    private var displayLink: CADisplayLink?
    private var lastLibVersion: UInt64 = 0
    private var lastPlayVersion: UInt64 = 0

    func bootstrapIfNeeded() {
        let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        _ = support.appendingPathComponent("resonance.sqlite")
        // TODO: Construct `ResonanceCore(dbPath:downloadsDir:coversDir:)`, register WakeListener,
        // and store `audioHandlePtr = core.audioEngineHandlePtr()`.
    }

    /// Reads ONLY changed slices when Rust fires the coalesced wake callback.
    func onVersionsChanged(libraryVersion: UInt64, playbackVersion: UInt64) {
        if libraryVersion != lastLibVersion {
            lastLibVersion = libraryVersion
            // TODO: Pull `core.librarySnapshot()` only.
            library.version = libraryVersion
        }
        if playbackVersion != lastPlayVersion {
            lastPlayVersion = playbackVersion
            // TODO: Pull `core.playbackSnapshot()` only.
            playback.version = playbackVersion
        }
    }

    func setFastMetersActive(_ active: Bool) {
        if active {
            guard displayLink == nil else { return }
            let link = CADisplayLink(target: self, selector: #selector(pollMeters))
            link.preferredFrameRateRange = CAFrameRateRange(minimum: 30, maximum: 60, preferred: 60)
            link.add(to: .main, forMode: .common)
            displayLink = link
        } else {
            displayLink?.invalidate()
            displayLink = nil
        }
    }

    @objc private func pollMeters() {
        // TODO: Call C ABI `resonance_audio_read_meters(UnsafeRawPointer, &meters)`.
        if playback.isPlaying && playheadMs < playback.durationMs {
            playheadMs += 16
        }
    }

    func play() {
        playback.isPlaying = true
        // TODO: core.play()
    }

    func pause() {
        playback.isPlaying = false
        // TODO: core.pause()
    }

    func commitSeek(ms: UInt64) {
        let target = playback.seekKind == "BufferedOnly" ? min(ms, playback.maxSeekableMs) : ms
        playheadMs = target
        // TODO: core.seekMs(target)
    }

    func updateOutputRoute(transport: String, deviceKey: String, displayName: String, maxRateHz: UInt32) {
        // TODO: core.updateOutputRoute(...)
    }
}
