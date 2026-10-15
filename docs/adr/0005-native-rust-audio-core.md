# ADR-0005: A native Rust audio core for desktop and Android

## Status

Accepted (2026-10-15) — direction chosen by the project owner during Track A planning.

## Context

Playback today:

- **Desktop** — `HtmlAudioController` drives a webview `<audio>` element. Bytes arrive
  over the `stream://` custom protocol: Rust mints the authenticated Subsonic URL, so
  credentials never enter the DOM or the persisted queue (the "credential-free playback
  protocol" in the changelog).
- **Android/iOS** — `NativeAudioController` drives `tauri-plugin-native-audio-api` v1.0.5,
  a third-party plugin with a narrow surface (it exposes playback rate but **no volume
  API**).
- Both sit behind one seam: `AudioController` in `src/lib/stores/audio_controller.ts`
  (extracted by ADR-0001). The player store, queue, scrobble and error paths do not know
  which implementation is live.

Consequences observed in the code:

1. **No audio processing is possible.** Gapless, crossfade, EQ, ReplayGain,
   pitch-preserved playback speed and sample-rate matching are all unreachable behind a
   webview `<audio>` element.
2. **Codec support is the user's GStreamer install.** On Linux, FLAC/Opus/AAC play only if
   the matching GStreamer plugin is present. We cannot ship or guarantee a decoder, so
   "supports virtually any format" is a promise about the user's machine, not our app.
3. **Errors are lies.** Slice 14: WebKitGTK reports a stream fetch that never produced
   bytes as `MEDIA_ERR_SRC_NOT_SUPPORTED` — the same code as a genuine decode failure. We
   patched the symptom with a reachability probe; the cause is that we cannot see the
   status of our own audio requests.
4. **We lose the axis we are being measured on.** `docs/competitive/README.md` A2:
   Supersonic (MPV gapless, 15-band EQ), Nokkvi (own PipeWire engine, opt-in
   bit-perfect), AmpSonic (gapless + equal-power crossfade + 10-band EQ + ReplayGain),
   NaviBeat (10-band EQ + ReplayGain + crossfade), Ferrosonic/Pawse/EKO (bit-perfect or
   exclusive output, honest signal path).

Options considered:

1. **Keep WebKitGTK `<audio>`** — rejected: no DSP, codec support stays the user's
   problem, and the error-opacity class of bug (slice 14) is structural.
2. **libmpv** (Supersonic/Feishin) — rejected: a heavy native dependency with its own
   packaging and codec-licensing surface; it replaces one opacity (GStreamer) with
   another, and it sits awkwardly inside a webview app.
3. **Media3/ExoPlayer on Android, webview on desktop** — rejected: two engines, two
   behaviours, two bug surfaces. Defeats "one core".
4. **A single Rust audio core** used on desktop and Android behind the existing
   `AudioController` seam. Decode `symphonia`, output `cpal`, DSP our own, resample
   `rubato`, source `reqwest`. Every dependency is MIT/Apache-2.0 → F-Droid-clean.

## Decision

Adopt option 4. New module `src-tauri/src/audio/`:

- `decode.rs` — symphonia: FLAC, ALAC, MP3, AAC, Vorbis, Opus, WAV, AIFF.
- `source.rs` — reqwest range requests, a ring buffer, and **gapless prefetch** of the
  next track; reuses the existing credential-free URL builder.
- `dsp.rs` — 10-band biquad EQ (31 Hz–16 kHz, ±12 dB); ReplayGain (track/album, preamp,
  clip prevention from each track's peak); **equal-power crossfade 1–12 s**; the gapless
  rule (no crossfade between consecutive album tracks; never on skips or radio).
- `output.rs` — cpal: ALSA/PipeWire on Linux, AAudio on Android.
- `resample.rs` — rubato, to match the device rate.

Frontend: a third `AudioController` implementation (Rust-backed) replaces the webview one
on desktop. `NativeAudioController` and `tauri-plugin-native-audio-api` are deleted once
the Android service (ADR-0006) feeds the same core. **The `AudioController` interface
does not change**, so the player store, queue, scrobble and classification paths are
untouched.

## Consequences

- **Positive** — gapless/EQ/ReplayGain/crossfade become ours rather than the desktop's;
  codec support stops depending on the user's GStreamer; error classification becomes
  truthful because we see the HTTP status; one engine on both platforms; deps are
  F-Droid-clean.
- **Cost** — ~2–3 weeks (Track B). The DSP is pure and unit-testable (biquad coefficients,
  ReplayGain math, crossfade envelope). The eval harness measures the gapless gap in
  milliseconds, CPU and memory.
- **Risk** — PipeWire/ALSA device handling on Linux; AAudio inside a background Android
  service (ADR-0006); resampling quality. All bounded, all measurable.
- **Deferred (should, not must)** — exclusive/bit-perfect output, sample-rate switching,
  256-band EQ (Symfonium's depth), DSD.
- **Cleanup** — slice 14's `probeStreamReachability` becomes unnecessary on desktop (the
  Rust source knows the status); remove it when the core lands, keep the classifier rules.
