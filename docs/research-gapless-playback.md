# Gapless Audio Playback in Tauri v2: Research & Comparison

**Date:** 2026-09-06
**Context:** Resonance is a desktop Subsonic/Navidrome client built with Tauri v2. It streams FLAC, MP3, AAC, OGG, and ALAC from a remote server. The current `<audio>` element implementation cannot achieve true gapless playback.

---

## Executive Summary

After investigating three approaches — HTML5 Audio, Rust native (Symphonia + cpal/rodio), and Tauri plugins — **Approach B (Rust Symphonia + cpal) is the recommended path**. It is the only approach that delivers true gapless playback on desktop, covers all required formats, and has been proven in production by multiple Tauri-based music players. The primary risk is the complexity of maintaining a custom audio pipeline, but this is mitigated by mature, well-maintained crates and proven prior art.

---

## Approach A: HTML5 Audio Element

### How It Works

The current `<audio>` element plays one file at a time. When a track ends, the browser tears down the playback context, fetches and decodes the next file, then begins playback — introducing an audible gap.

### Can It Do Gapless?

**Not natively.** The HTML5 `<audio>` element was designed for playing individual media files, not continuous audio streams. Key limitations:

1. **No sample-level control.** You cannot access raw PCM samples, schedule them on a timeline, or control exactly when the next track's first sample is heard.
2. **Buffer teardown on track change.** When `src` is reassigned or the `ended` event fires, the browser destroys and rebuilds the decoding pipeline. This introduces a gap of 50-500ms depending on the browser, codec, and buffer state.
3. **Codec-specific priming/padding.** MP3 and AAC files contain "priming samples" (decoder warm-up silence at the start) and "padding" (trailing silence). The `<audio>` element does not strip these — you hear them as gaps. FLAC and OGG Vorbis do not have this problem.
4. **Last-chunk truncation.** HTML5 Audio often cuts off the last few milliseconds of a file, making gapless transitions impossible even with preloading tricks.

_Sources: [Audiqa blog — Building gapless playback](https://blog.audiqa.app/building-gapless-playback-into-audiqa-and-its-challenges/), [Gapless-5 README](https://github.com/regosen/gapless-5), [Slav Basharov — Road to gapless](https://slavbasharov.com/blog/musicat-road-to-gapless)_

### Workaround Libraries

**Gapless-5** (`@regosen/gapless-5`) is the most mature JavaScript gapless library. It works by:

- Using **two** `<audio>` elements and the **Web Audio API** together.
- Starting playback immediately with HTML5 Audio, then seamlessly switching to Web Audio API (`AudioBuffer` + `AudioBufferSourceNode`) once the full file is decoded.
- Pre-loading future tracks as raw buffers and scheduling them via `AudioContext`.

**Limitations:**

- Web Audio API cannot begin playback until the file is **fully downloaded**. For streaming from a Subsonic server, this means waiting for the entire file to transfer before gapless works.
- On mobile Safari, Web Audio API is throttled/disabled in background, falling back to HTML5 (loss of gapless).
- The HTML5-to-Web Audio handoff can produce a brief audible blip ("engine switched from html5 to web audio").
- No control over codec-level priming sample removal — browser handles (or mishandles) this.

_Sources: [Gapless-5 GitHub](https://github.com/regosen/gapless-5), [Gapless.js — Ask HN](https://ask.rivestack.io/story/show-hn-gaplessjs-gapless-web-audio-playback-47222271)_

### Crossfade

Crossfade **is possible** with the `<audio>` element by playing two elements simultaneously and ramping volume. Libraries like Gapless-5 support this (25-50ms recommended). However:

- Crossfade masks gaps rather than eliminating them — there is still a seam.
- True album-gapless playback (e.g., Pink Floyd's _Dark Side of the Moon_) requires zero-gap, which crossfade cannot achieve.
- Web Audio API `GainNode` crossfades are sample-accurate but require fully decoded buffers.

### Browser/Engine Limitations in Tauri

Tauri v2 uses the system webview (WebKit on macOS, WebView2 on Windows, WebKitGTK on Linux). Each has different audio behavior:

- **WebKitGTK (Linux):** Most limited Web Audio support; may have higher latency.
- **WebKit (macOS):** Better, but background throttling can cause stutter.
- **WebView2 (Windows):** Generally capable, but no guarantee of gapless behavior.

None of these webviews provide access to raw audio output or bypass the `<audio>` element's pipeline.

### Verdict

| Criterion                | Rating                                                |
| ------------------------ | ----------------------------------------------------- |
| Gapless quality          | Poor — unavoidable gaps due to browser pipeline       |
| Crossfade                | Possible but masks gaps, not true gapless             |
| Reliability              | High for basic playback, low for gapless              |
| Maintenance burden       | Low (browser handles everything)                      |
| Format support           | FLAC, MP3, AAC, OGG all work; ALAC varies by platform |
| Long-term sustainability | Poor — limited by webview capabilities                |

---

## Approach B: Rust Symphonia + cpal (Recommended)

### How It Works

A dedicated Rust thread handles the full audio pipeline:

1. **Decoding:** Symphonia decodes the audio file into raw PCM samples.
2. **Sample rate conversion:** If needed, resamples to match the output device's sample rate.
3. **Output:** cpal writes PCM samples directly to the OS audio device via a ring buffer.
4. **Gapless scheduling:** When a track ends, the decoder immediately begins the next file and writes its first samples into the same cpal stream — no buffer teardown, no pipeline restart.

### Symphonia — Maturity & Format Support

Symphonia is a **pure Rust** audio decoding and media demuxing library. Current version: **0.6.0** (released May 2026).

**Stars:** 3.4k | **Forks:** 234 | **License:** MPL-2.0

| Format  | Codec  | Status        | Gapless | Feature Flag               |
| ------- | ------ | ------------- | ------- | -------------------------- |
| FLAC    | FLAC   | **Excellent** | Yes     | `flac` (default)           |
| MP3     | MP3    | **Excellent** | Yes     | `mp3`                      |
| OGG     | Vorbis | **Excellent** | Yes     | `vorbis` + `ogg` (default) |
| MP4/M4A | AAC-LC | Great         | No      | `aac`                      |
| MP4/M4A | ALAC   | Great         | Yes     | `alac`                     |
| WAV     | PCM    | **Excellent** | Yes     | `pcm` + `wav` (default)    |
| AIFF    | PCM    | Great         | Yes     | `aiff`                     |

**Gapless support:** Symphonia explicitly supports gapless playback for formats where both the demuxer and decoder implement it. For Resonance's formats:

- **FLAC:** Excellent + gapless — perfect.
- **MP3:** Excellent + gapless — handles priming/padding removal.
- **OGG Vorbis:** Excellent + gapless — perfect.
- **ALAC:** Great + gapless — works.
- **AAC:** Great but **no gapless** — AAC-LC decoder does not strip priming samples. This is a known limitation. For AAC gapless, you would need the `symphonia-adapter-fdk-aac` third-party adapter or handle priming sample trimming manually.

**Performance:** Symphonia decoders are generally within ±15% of FFmpeg. FLAC is 29-49% faster than FFmpeg. ALAC is 19-27% faster.

**Safety:** 100% safe Rust, no `unsafe` code, fuzz-tested.

_Sources: [Symphonia GitHub](https://github.com/pdeljanov/Symphonia), [Symphonia docs.rs](https://docs.rs/symphonia/latest), [Symphonia 0.6 release](https://github.com/pdeljanov/Symphonia/releases)_

### cpal — Maturity & Output

cpal is the **standard Rust cross-platform audio I/O library**. Current version: **0.18.0** (released 2026).

**Stars:** 3.9k | **Forks:** 541 | **License:** Apache-2.0

| Platform | Default Backend | Optional Backends          |
| -------- | --------------- | -------------------------- |
| Linux    | ALSA            | PipeWire, PulseAudio, JACK |
| macOS    | CoreAudio       | JACK                       |
| Windows  | WASAPI          | ASIO, JACK                 |

**Key features relevant to gapless:**

- Callback-based output model: your `data_callback` fills a buffer on a real-time thread.
- Accurate timestamps across all backends (fixed in 0.18).
- Native PipeWire and PulseAudio backends (0.18).
- `Stream::drain()` support for clean shutdown.

**Known issues (Linux/PipeWire):**

- `BufferSize::Default` can be very large on PipeWire (~2 seconds), causing playback to appear to fast-forward. **Mitigation:** Use `cpal::BufferSize::Fixed(1024)` or similar.
- ALSA requires `libasound2-dev` build dependency.

_Sources: [cpal GitHub](https://github.com/RustAudio/cpal), [cpal 0.18.0 release](https://github.com/RustAudio/cpal/releases/tag/v0.18.0)_

### Rodio (Optional Higher-Level Layer)

Rodio is a higher-level audio playback library built on cpal + Symphonia. Version **0.22.2** (Feb 2026).

**Stars:** 2.4k | **License:** Apache-2.0

Rodio provides:

- `Sink`/`Player` abstractions for playback control.
- Built-in gapless support via `DecoderBuilder::with_gapless(true)` (uses Symphonia internally).
- `Source` trait for composable audio processing.
- Mixer for simultaneous sounds.

**For Resonance's use case, rodio may not be necessary.** Direct cpal usage gives more control over the ring buffer and scheduling, which is important for:

- Pre-decoding the next track in the background.
- Streaming from a Subsonic server (network I/O interleaved with decoding).
- Precise gapless handoff between tracks.

However, rodio is a viable option if you want to avoid building the output layer from scratch.

_Sources: [rodio GitHub](https://github.com/RustAudio/rodio), [rodio docs.rs](https://docs.rs/rodio)_

### Proven Prior Art in Tauri

Multiple production Tauri v2 music players use Symphonia + cpal for gapless:

1. **Musicat** (`basharovV/musicat`) — Tauri v2 + Svelte desktop player. Uses Symphonia + cpal on a dedicated Rust thread. Has gapless playback (same sample rate). The developer [documented the entire journey](https://slavbasharov.com/blog/musicat-road-to-gapless) of trying WebAudio approaches and ultimately moving to native Rust audio.

2. **TauriTidal** (`Kadajett/Tauri-Tidal`) — Tauri v2 Tidal client. Uses Symphonia for decoding (FLAC, AAC, MP3, WAV, OGG) and cpal for output. Described as "gapless-ready audio pipeline with track preloading."

3. **Lyra Music** (`twtrubiks/lyra-music`) — Tauri 2 + Svelte 5 player. Uses rodio 0.22 for audio. Supports gapless via pre-decoding next track and appending to the same sink.

4. **Aideo** (`alirull18/aideo-music-player`) — Tauri v2 music player. Uses WASAPI directly. Supports "Seamless Gapless Audio."

### Dual-Buffer Gapless Architecture

The proven pattern for gapless with Symphonia + cpal:

```
┌─────────────────────────────────────────────────┐
│                   Rust Backend                   │
│                                                  │
│  ┌──────────┐   ┌──────────┐   ┌──────────────┐│
│  │ Decoder  │──▶│ Ring     │──▶│ cpal         ││
│  │ Thread   │   │ Buffer   │   │ output thread││
│  └──────────┘   └──────────┘   └──────────────┘│
│       ▲                                          │
│       │                                          │
│  ┌──────────┐                                    │
│  │ Track    │  When current track decoder yields │
│  │ Preloader│  EOF → immediately open next file  │
│  └──────────┘  and continue writing to ring buf  │
│                                                  │
│  Frontend ←── IPC ──→ Commands: play, pause,     │
│                        seek, set-volume, next     │
└─────────────────────────────────────────────────┘
```

### Verdict

| Criterion                | Rating                                                                                                                                                                 |
| ------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Gapless quality          | **Excellent** — true sample-accurate gapless                                                                                                                           |
| Crossfade                | Full control — can implement any curve                                                                                                                                 |
| Reliability              | High — proven in production by multiple apps                                                                                                                           |
| Maintenance burden       | **Medium-High** — custom audio pipeline code to maintain                                                                                                               |
| Format support           | FLAC (excellent+gapless), MP3 (excellent+gapless), OGG (excellent+gapless), ALAC (great+gapless), AAC (great, gapless requires manual priming trim or fdk-aac adapter) |
| Long-term sustainability | **Excellent** — pure Rust, no system dependencies (except ALSA dev headers), active maintenance, large community                                                       |

---

## Approach C: Tauri Plugin (tauri-plugin-native-audio)

### Does It Exist?

Yes. **`tauri-plugin-native-audio`** (v1.0.5, published March 2026) by `uvarov-frontend`.

- **GitHub:** [uvarov-frontend/tauri-plugin-native-audio](https://github.com/uvarov-frontend/tauri-plugin-native-audio)
- **Crate:** [crates.io/crates/tauri-plugin-native-audio](https://crates.io/crates/tauri-plugin-native-audio)
- **npm:** `tauri-plugin-native-audio-api` (156 weekly downloads)
- **Total crate downloads:** 1,456

### Platform Support

| Platform | Supported              |
| -------- | ---------------------- |
| Linux    | **No**                 |
| Windows  | **No**                 |
| macOS    | **No**                 |
| Android  | Yes (Media3 ExoPlayer) |
| iOS      | Yes (AVPlayer)         |

**This plugin is mobile-only.** It uses Android's ExoPlayer and iOS's AVPlayer — native mobile media frameworks. It does **not** support desktop platforms (Linux, Windows, macOS).

### Features

- `setSource`, `play`, `pause`, `seekTo`, `setRate`, `getState`
- Background playback with notification/lock screen controls
- Native progress checkpoint (survives WebView suspension)
- State synchronization via `native_audio_state` event

### Gapless Support

The plugin does **not mention gapless playback** anywhere in its documentation. Both ExoPlayer (Android) and AVPlayer (iOS) can achieve gapless on their respective platforms, but:

1. The plugin API is single-source — there is no explicit "queue next track" or "preload" command.
2. The plugin has no desktop support, so this is moot for Resonance.

### Maturity

- First published: February 2026 (7 months old)
- 6 releases in rapid succession (v1.0.0 through v1.0.5) — suggests active iteration
- README notes: "This plugin was fully developed with the help of AI"
- 0 dependents on crates.io
- Very small community (156 weekly npm downloads)

### Verdict

| Criterion                | Rating                                                                       |
| ------------------------ | ---------------------------------------------------------------------------- |
| Gapless quality          | N/A — no desktop support                                                     |
| Crossfade                | N/A — no desktop support                                                     |
| Reliability              | Unknown — too new, too few users                                             |
| Maintenance burden       | Low (if it worked) — but it doesn't cover desktop                            |
| Format support           | Mobile-native codecs only; no desktop                                        |
| Long-term sustainability | **Poor for this use case** — designed for mobile; no desktop roadmap visible |

---

## Comparison Table

| Criterion                    | A: HTML5 Audio                     | B: Symphonia + cpal                                         | C: Tauri Plugin          |
| ---------------------------- | ---------------------------------- | ----------------------------------------------------------- | ------------------------ |
| **True gapless**             | No                                 | **Yes**                                                     | No (desktop)             |
| **Crossfade**                | Possible (masks gaps)              | Full control                                                | N/A (desktop)            |
| **Format coverage**          | FLAC, MP3, AAC, OGG, ALAC (varies) | FLAC, MP3, OGG, ALAC (all gapless); AAC (needs manual trim) | Mobile codecs only       |
| **AAC gapless**              | Browser-dependent                  | Requires `fdk-aac` adapter or manual priming removal        | N/A                      |
| **Reliability**              | High (basic playback)              | High (proven in production)                                 | Unknown                  |
| **Maintenance**              | Low                                | Medium-High                                                 | Low (if applicable)      |
| **Desktop support**          | Yes (webview)                      | **Yes (native)**                                            | **No**                   |
| **Latency control**          | None                               | Full (buffer size, RT priority)                             | None (desktop)           |
| **Network streaming**        | Built-in (browser handles)         | Custom (reqwest + ring buffer)                              | Built-in (mobile only)   |
| **Background playback**      | Webview-dependent                  | OS-native (runs independently)                              | N/A (desktop)            |
| **CPU usage**                | Low (browser)                      | 15-20% (per Musicat)                                        | N/A                      |
| **Dependencies**             | None (browser)                     | `symphonia`, `cpal` (pure Rust, minimal)                    | N/A                      |
| **Community/ecosystem**      | Mature (web)                       | Growing (3.4k + 3.9k stars)                                 | Very new (156 downloads) |
| **Long-term sustainability** | Poor (limited by webview)          | **Excellent**                                               | Poor (mobile-only)       |

---

## Recommendation

### Adopt Approach B: Rust Symphonia + cpal

**Rationale:**

1. **It is the only approach that delivers true gapless on desktop.** HTML5 Audio cannot achieve it; the Tauri plugin does not support desktop.

2. **Proven in production by identical apps.** Musicat, TauriTidal, and Lyra Music are all Tauri v2 desktop music players using this exact stack. Musicat's developer [documented the failed WebAudio approaches](https://slavbasharov.com/blog/musicat-road-to-gapless) and concluded: "In hindsight, building a desktop audio player using web technologies probably wasn't the best idea. But I'm happy with a hybrid architecture where Rust is the I/O, audio, heavy-lifting layer, and the Svelte app is just the presentation layer."

3. **Format coverage is excellent.** FLAC, MP3, OGG Vorbis, and ALAC all have Excellent/Great status with explicit gapless support. AAC-LC is the only gap that requires handling (either via `symphonia-adapter-fdk-aac` for full gapless, or manual priming-sample trimming — ~2,112 samples for AAC, which is ~48ms at 44.1kHz).

4. **Pure Rust, minimal dependencies.** Symphonia is 100% safe Rust with no C dependencies. cpal requires ALSA dev headers on Linux (standard build dep). No FFmpeg, GStreamer, or MPV required.

5. **Full control over the audio pipeline.** You can implement:
   - Pre-decoding of the next track while the current one plays.
   - Sample-rate-aware output (reinitialize cpal stream on rate change, or resample in Rust).
   - Volume control at the sample level.
   - Precise seeking without approximation.
   - Visualization via FFT on the PCM stream.

6. **Long-term sustainability.** Both Symphonia (3.4k stars, v0.6, actively developed toward multimedia) and cpal (3.9k stars, v0.18, native PipeWire/PulseAudio backends) are under active development by the RustAudio community and have strong trajectory.

### Implementation Strategy

1. **Start with rodio** for rapid prototyping (it wraps cpal + Symphonia and provides gapless out of the box via `DecoderBuilder::with_gapless(true)`). Validate the architecture works.

2. **Drop to cpal directly** if rodio's abstractions get in the way of streaming from a Subsonic server (network I/O + decoding + output interleaving). Musicat and TauriTidal both use cpal directly.

3. **Handle AAC gapless** by either:
   - Using `symphonia-adapter-fdk-aac` (wraps libfdk-aac, requires C dependency).
   - Manually trimming ~2,112 priming samples from AAC files (read from the `edit` box in the MP4 container).
   - Accepting a small gap for AAC tracks (pragmatic compromise — most Subsonic libraries are FLAC/MP3 dominant).

4. **Keep the frontend as presentation only.** Communicate via Tauri IPC commands: `play(url)`, `pause()`, `seek(position)`, `set_volume(level)`, `next()`. The Rust backend owns all audio state.

### Architecture Diagram

```
┌─────────────────────────────────────────────────────────┐
│                    Resonance Tauri v2                    │
│                                                         │
│  ┌─────────────────┐         ┌───────────────────────┐ │
│  │   Frontend       │  IPC    │   Rust Backend        │ │
│  │   (Svelte/TS)    │◀──────▶│                       │ │
│  │                   │        │  ┌─────────────────┐  │ │
│  │  - UI state       │        │  │ SubsonicClient   │  │ │
│  │  - Queue display  │        │  │ (stream URLs)    │  │ │
│  │  - Album art      │        │  └────────┬────────┘  │ │
│  │  - Seek bar       │        │           │           │ │
│  └─────────────────┘        │  ┌────────▼────────┐  │ │
│                               │  │ Audio Engine     │  │ │
│                               │  │                  │  │ │
│                               │  │ ┌──────────────┐│  │ │
│                               │  │ │ TrackPreloader││  │ │
│                               │  │ │ (fetch bytes) ││  │ │
│                               │  │ └──────┬───────┘│  │ │
│                               │  │        │        │  │ │
│                               │  │ ┌──────▼───────┐│  │ │
│                               │  │ │ Symphonia     ││  │ │
│                               │  │ │ Decoder       ││  │ │
│                               │  │ │ (PCM output)  ││  │ │
│                               │  │ └──────┬───────┘│  │ │
│                               │  │        │        │  │ │
│                               │  │ ┌──────▼───────┐│  │ │
│                               │  │ │ Ring Buffer   ││  │ │
│                               │  │ └──────┬───────┘│  │ │
│                               │  │        │        │  │ │
│                               │  │ ┌──────▼───────┐│  │ │
│                               │  │ │ cpal Output   ││  │ │
│                               │  │ │ (OS audio)    ││  │ │
│                               │  │ └──────────────┘│  │ │
│                               │  └─────────────────┘  │ │
│                               └───────────────────────┘ │
└─────────────────────────────────────────────────────────┘
```

---

## Implementation Status (as of 2026-10-02)

This section records what is actually implemented in Resonance today, so the
recommendation above is not mistaken for shipped behavior.

### Gapless playback: not implemented

Resonance does **not** ship gapless playback. There is no Symphonia, cpal, or
rodio dependency in `src-tauri/Cargo.toml`, and the `generate_handler!`
registry in `src-tauri/src/lib.rs` has no `play`/`pause`/`seek`/`set_volume`
audio commands. All playback runs through the webview via the HTML5 `<audio>`
element (Approach A in this document) or the optional Tauri native-audio
plugin (Approach C). The recommendation above — Approach B — remains future
work.

### What is implemented: controller abstraction

Playback is behind the `AudioController` interface
(`src/lib/stores/audio_controller.ts`), with two adapters and a capability
flag on each so callers can gate UI and behavior on what a controller can
actually do:

| Capability                | `HtmlAudioController` | `NativeAudioController` |
| ------------------------- | --------------------- | ----------------------- |
| `supportsVolume`          | `true`                | `false` (no volume API in `tauri-plugin-native-audio` v1.0.5; requested volume is tracked but never applied) |
| `supportsPlaybackRate`    | `true`                | `true` (`setRate`, fire-and-forget) |
| `setSrc`/`play`/`pause`/`seek` | yes              | yes (errors surface via the controller's `error` event, redacted) |

Controller selection happens once at startup in `src/routes/+layout.svelte`:
a mobile user agent **or** a viewport narrower than 768px selects
`NativeAudioController`; otherwise `HtmlAudioController`.

The player store (`src/lib/stores/player.svelte.ts`) reads these flags into
`supportsVolume` / `supportsPlaybackRate` state and skips (or warns on)
volume and speed changes the active controller cannot honor.

### Crossfade (Approach A approximation, not gapless)

Resonance approximates seamless transitions with a second `<audio>` element
and an equal-power volume ramp: when `crossfade_seconds` is set (2/5/10s) the
next stream is resolved early and both elements ramp simultaneously. On
failure — stream resolution rejected, ramp aborted, or handoff to the new
element failed — the crossfade is aborted, the outgoing track's volume is
restored, and playback continues on the original element with a warning
toast; a handoff failure retries the current track once. This is a fade
between two decoders, so a boundary gap is still possible; true gapless
requires Approach B.

### What Approach B would still require

- New crates (`symphonia`, `cpal` or `rodio`) — intentionally avoided so far
  (no new runtime dependencies were added for the controller/crossfade work).
- Rust-side audio commands registered in `src-tauri/src/lib.rs`
  (`play`/`pause`/`seek`/`set_volume`/`next`) plus frontend IPC wiring.
- Pre-decoding the next track while the current one plays, sample-rate
  handling, and AAC priming-sample trimming as described above.

The `AudioController` seam is the intended integration point: a future
`RustAudioController` implements the same interface and sets
`supportsVolume = true`, so the player store and UI need no structural
changes.

---

## Sources

| Source                             | URL                                                                               |
| ---------------------------------- | --------------------------------------------------------------------------------- |
| Symphonia GitHub                   | https://github.com/pdeljanov/Symphonia                                            |
| Symphonia docs.rs                  | https://docs.rs/symphonia/latest                                                  |
| Symphonia 0.6 release              | https://github.com/pdeljanov/Symphonia/releases                                   |
| cpal GitHub                        | https://github.com/RustAudio/cpal                                                 |
| cpal 0.18.0 release                | https://github.com/RustAudio/cpal/releases/tag/v0.18.0                            |
| rodio GitHub                       | https://github.com/RustAudio/rodio                                                |
| rodio docs.rs                      | https://docs.rs/rodio                                                             |
| Musicat (gapless Tauri player)     | https://github.com/basharovV/musicat                                              |
| Musicat — Road to gapless          | https://slavbasharov.com/blog/musicat-road-to-gapless                             |
| TauriTidal (Tauri v2 + Symphonia)  | https://github.com/Kadajett/Tauri-Tidal                                           |
| Lyra Music (Tauri 2 + rodio)       | https://github.com/twtrubiks/lyra-music                                           |
| Gapless-5 (JS library)             | https://github.com/regosen/gapless-5                                              |
| Gapless.js (JS library)            | https://gapless.saewitz.com                                                       |
| Audiqa — Building gapless playback | https://blog.audiqa.app/building-gapless-playback-into-audiqa-and-its-challenges/ |
| tauri-plugin-native-audio          | https://github.com/uvarov-frontend/tauri-plugin-native-audio                      |
| cpal PipeWire buffer size issue    | https://github.com/RustAudio/cpal/issues/1190                                     |
