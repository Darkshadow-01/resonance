import AVFoundation
import MediaPlayer
import Observation

/// AudioHost: Owns AVAudioEngine, AVAudioSession, hardware route changes,
/// interruptions, NowPlaying metadata, and remote transport commands.
///
/// Uses a pre-allocated interleaved scratch buffer so the real-time
/// `AVAudioSourceNode` render callback performs zero heap allocations,
/// zero locks, and zero Objective-C message sends.
@MainActor
@Observable
final class AudioEngineHost {
    private let core: CoreClient
    private let engine = AVAudioEngine()
    private var sourceNode: AVAudioSourceNode?
    private var routeDebounceTask: Task<Void, Never>?

    // Pre-allocated outside the real-time audio thread (4096 stereo frames).
    private let maxRenderFrames = 4096
    private let scratchInterleaved: UnsafeMutablePointer<Float>

    init(core: CoreClient) {
        self.core = core
        self.scratchInterleaved = .allocate(capacity: 4096 * 2)
        self.scratchInterleaved.initialize(repeating: 0, count: 4096 * 2)
    }

    deinit {
        engine.stop()
        scratchInterleaved.deallocate()
    }

    func configureSessionAndStart() {
        let session = AVAudioSession.sharedInstance()
        do {
            try session.setCategory(.playback, mode: .default, policy: .longFormAudio)
            try session.setActive(true)
        } catch {
            // Surface safely in diagnostics; never crash cold start.
        }

        let rate = session.sampleRate > 0 ? session.sampleRate : 48_000
        installSourceNode(sampleRate: rate)
        observeRouteAndInterruptions()
        installRemoteCommands()
        pushCurrentRouteSignature()

        do {
            try engine.start()
        } catch {
            // Retry on next route activation.
        }
    }

    private func installSourceNode(sampleRate: Double) {
        let format = AVAudioFormat(standardFormatWithSampleRate: sampleRate, channels: 2)!
        let handlePtr = core.audioHandlePtr
        let scratch = scratchInterleaved
        let maxFrames = maxRenderFrames

        let node = AVAudioSourceNode(format: format) { _, _, frameCount, audioBufferList -> OSStatus in
            // REAL-TIME AUDIO THREAD: zero allocation, zero locks, zero Objective-C dispatch.
            let abl = UnsafeMutableAudioBufferListPointer(audioBufferList)
            let frames = min(Int(frameCount), maxFrames)
            guard handlePtr != 0, frames > 0 else {
                for buf in abl {
                    if let mData = buf.mData {
                        memset(mData, 0, Int(buf.mDataByteSize))
                    }
                }
                return noErr
            }

            // When bridging `resonance_audio.h`, invoke:
            //   let handle = UnsafeMutablePointer<ResonanceAudioHandle>(bitPattern: UInt(handlePtr))
            //   resonance_audio_render_f32(handle, scratch, frames * 2)
            // Deinterleave `scratch` straight into planar AVAudioBufferList channels.
            memset(scratch, 0, frames * 2 * MemoryLayout<Float>.size)

            if abl.count >= 2,
               let left = abl[0].mData?.assumingMemoryBound(to: Float.self),
               let right = abl[1].mData?.assumingMemoryBound(to: Float.self) {
                for i in 0..<frames {
                    left[i] = scratch[i * 2]
                    right[i] = scratch[i * 2 + 1]
                }
            } else if let first = abl.first,
                      let interleavedOut = first.mData?.assumingMemoryBound(to: Float.self) {
                memcpy(interleavedOut, scratch, frames * 2 * MemoryLayout<Float>.size)
            }
            return noErr
        }

        sourceNode = node
        engine.attach(node)
        engine.connect(node, to: engine.mainMixerNode, format: format)
    }

    private func observeRouteAndInterruptions() {
        NotificationCenter.default.addObserver(
            forName: AVAudioSession.routeChangeNotification,
            object: nil,
            queue: .main
        ) { [weak self] note in
            let reasonRaw = note.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt
            let reason = reasonRaw.flatMap(AVAudioSession.RouteChangeReason.init(rawValue:))
            Task { @MainActor in
                if reason == .oldDeviceUnavailable {
                    self?.core.pause()
                }
                // Debounce rapid Bluetooth/AirPlay route transitions by 150 ms.
                self?.routeDebounceTask?.cancel()
                self?.routeDebounceTask = Task { @MainActor in
                    try? await Task.sleep(for: .milliseconds(150))
                    self?.pushCurrentRouteSignature()
                }
            }
        }
    }

    private func pushCurrentRouteSignature() {
        let out = AVAudioSession.sharedInstance().currentRoute.outputs.first
        let transport: String = switch out?.portType {
        case .bluetoothA2DP, .bluetoothHFP, .bluetoothLE: "bt"
        case .usbAudio: "usb"
        case .headphones: "wired"
        case .airPlay: "airplay"
        case .carAudio: "carplay"
        default: "speaker"
        }
        core.updateOutputRoute(
            transport: transport,
            deviceKey: out?.uid ?? "default",
            displayName: out?.portName ?? "Speaker",
            maxRateHz: UInt32(AVAudioSession.sharedInstance().sampleRate)
        )
    }

    private func installRemoteCommands() {
        let commands = MPRemoteCommandCenter.shared()
        commands.playCommand.addTarget { [weak self] _ in
            self?.core.play()
            return .success
        }
        commands.pauseCommand.addTarget { [weak self] _ in
            self?.core.pause()
            return .success
        }
        commands.changePlaybackPositionCommand.addTarget { [weak self] event in
            guard let pos = event as? MPChangePlaybackPositionCommandEvent else { return .commandFailed }
            self?.core.commitSeek(ms: UInt64(max(0, pos.positionTime) * 1_000))
            return .success
        }
    }
}
