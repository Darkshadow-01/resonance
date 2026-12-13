# ADR-0012: Automatic sample-rate switching and exclusive-mode scope

## Status

Proposed (2026-12-11).

Amends [ADR-0005](0005-native-rust-audio-core.md) (which listed "exclusive/bit-perfect output, sample-rate switching" together as deferred). Does not alter [ADR-0011](0011-tauri-free-domain-core.md): the engine and its output selection remain inside `resonance-core`, with `#![forbid(unsafe_code)]` intact.

## Context

`CpalOutput::open()` currently opens the selected output device using its host-reported default configuration (`cpal::Device::default_output_config()`), which on Linux PipeWire/ALSA and Windows WASAPI typically settles at `44100 Hz` or `48000 Hz`. Every high-resolution source (`88.2 kHz`, `96 kHz`, `192 kHz`) is therefore forced through `rubato` resampling even when the attached DAC supports the source rate natively.

At the same time, true hardware exclusive mode cannot be implemented honestly on top of the workspace's pinned `cpal = "0.15.3"` dependency:

1. `cpal::Device::build_output_stream` opens WASAPI streams in shared mode unconditionally (`AUDCLNT_SHAREMODE_SHARED`) and does not expose `IAudioClient::Initialize` share-mode flags.
2. `cpal` has no CoreAudio hog-mode (`kAudioDevicePropertyHogMode`) or integer stream-format lock API on macOS, nor direct `hw:` exclusive open flags in the uniform trait surface.
3. Implementing OS-native exclusive backends (`wasapi`/`winapi` COM FFI, `coreaudio-sys` / AudioToolbox, direct `alsa::pcm` bypass) requires substantial `unsafe` platform bindings that are explicitly forbidden in `resonance-core` (`[lints.rust] unsafe_code = "forbid"` in `src-tauri/core/Cargo.toml`), and must live in isolated platform-adapter crates when tackled.

Meanwhile, `OutputDeviceInfo.shared_mode` already exists on the wire and in the signal-path readout (`Engine` status), so any claim of exclusive output without a real exclusive backend would mislead users about their signal path.

## Decision

Split the deferred item from ADR-0005 into two explicit stages:

1. **Stage A (scoped now — Rank 3): Automatic DAC sample-rate switching in `CpalOutput` + `Engine`.**
   - Extend `OutputOpenOptions` (`src-tauri/core/src/audio/output.rs`) with `preferred_sample_rate: Option<u32>`.
   - Extend `AudioOutputFactory::open_with_options` so `CpalOutput::open_device_with_options` queries `device.supported_output_configs()` and selects a supported `StreamConfig` whose sample-rate range covers `preferred_sample_rate` (preferring an exact single-rate match, then a containing range, falling back cleanly to `default_output_config()` when unavailable or unsupported).
   - Wire `Engine` track-load and gapless transition paths so when `auto_sample_rate` is enabled and the incoming track's `source_rate` differs from the active device rate, `Engine` reopens the output device via `Engine::switch_output` and rebuilds the `Pipeline` converter (`Pipeline::reconfigure_device`) only when the new device rate differs.
   - Keep `Resampler` as an automatic no-op passthrough whenever `device.sample_rate == source_rate`, so matching DACs receive unresampled audio without disabling software volume or EQ.

2. **Stage B (explicitly deferred): True exclusive / bit-perfect hardware mode with honest `shared_mode` reporting.**
   - Do **not** fake exclusive mode through `cpal`. Keep `shared_mode: true` when streams open through shared OS mixers (such as PipeWire/PulseAudio/WASAPI shared) rather than marking them exclusive.
   - Gate any future true exclusive mode behind dedicated OS-native adapter crates outside `resonance-core` (mirroring the `resonance-android-context` crate boundary established in ADR-0011 / Ticket 59) so `resonance-core` retains `#![forbid(unsafe_code)]`.
   - Defer UI exposure of an exclusive-mode toggle until a real exclusive backend is implemented and measured on target hardware, preserving honest capability reporting in the signal path.

## Consequences

- **Positive** — Desktop/external DAC listeners gain native source-rate negotiation (`44.1 / 48 / 88.2 / 96 / 192 kHz`) without introducing any `unsafe` code into `resonance-core`, changing `deny.toml` licences, or adding platform FFI build risk.
- **Positive** — Listeners always see the truth in the signal-path badge: when the OS mixer handles shared access, `shared_mode` stays `true` instead of overclaiming bit-perfect exclusive ownership.
- **Cost** — Switching sample rates across consecutive tracks with different native rates incurs a device reopen boundary (flushing the ring buffer cleanly rather than maintaining one continuous converter stream across two different hardware clocks). Gapless chaining remains seamless whenever consecutive tracks share the negotiated rate.
- **Follow-up** — Any future exclusive backend (WASAPI `AUDCLNT_SHAREMODE_EXCLUSIVE`, CoreAudio `kAudioDevicePropertyHogMode`, ALSA direct `hw:` PCM) requires its own platform crate, licence review against `deny.toml`, and hardware-in-the-loop verification before exposing an exclusive toggle in Settings.
