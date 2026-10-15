# ADR-0005: A native Rust audio core for desktop and Android

## Status

Accepted (2026-10-15) — direction chosen by the project owner during Track A planning.

**Amended 2026-10-15 (slice 19b): three claims in this ADR were wrong and are corrected in
the open, below.** The dependencies are not all MIT/Apache-2.0; the decoder does not ship
Opus; and "gapless" is true for MP3/FLAC/WAV but not for AAC-in-MP4. The direction is
unchanged — none of the three is a reason to pick a different core — but the licence line,
the codec list and the gapless claim must read what the build actually contains.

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
   `rubato`, source `reqwest`. Every dependency is an OSI/FSF-approved free-software
   licence → F-Droid-clean. _(Corrected in slice 19b — the licences are **not** all
   MIT/Apache-2.0: symphonia is MPL-2.0, cpal Apache-2.0, rubato MIT. See the amendment.)_

## Decision

Adopt option 4. New module `src-tauri/src/audio/`:

- `decode.rs` — symphonia: FLAC, ALAC, MP3, AAC, Vorbis, ADPCM and PCM (WAV/AIFF), in
  Ogg, MP4, Matroska, RIFF and CAF containers. **Not Opus** — see the amendment.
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

## Amendment — slice 19b (2026-10-15): what the decoder actually does

Written when `audio/decode.rs` landed with its fixtures, so the corrections carry numbers
rather than assurances. Every figure here is a test assertion in that file.

1. **Licences (corrected).** This ADR claimed every dependency was MIT/Apache-2.0. It is
   not: **symphonia is MPL-2.0**, cpal is Apache-2.0, rubato is MIT. This does not break
   F-Droid: all three are OSI-approved and FSF-listed free-software licences, and MPL-2.0's
   file-level copyleft obligations attach only if we modify symphonia's files — we depend on
   it unmodified. Recording it here rather than leaving the tidy-but-false claim standing.

2. **No Opus (corrected).** `decode.rs` cannot decode Opus, and neither symphonia 0.5.5
   (pinned) nor 0.6.1 ships a `symphonia-codec-opus`. The concrete consequence: a Navidrome
   `format=opus` transcode is **unplayable** by this engine, so Opus must not be offered as a
   transcode target on a client that uses it. Adding Opus means a different decoder
   (`libopus`/`opus` bindings) or a future symphonia release; it is its own decision, not a
   feature flag. The previously listed "Opus, AIFF" set was aspirational and is corrected
   above to the codecs the build actually contains.

3. **AAC-in-MP4 is not gapless (corrected).** `enable_gapless: true` is set on the format
   options and it works: the MP3 fixture's 1105 samples of encoder delay and 542 of padding
   are trimmed, yielding the source's 11025 frames exactly. But AAC in an MP4 container
   reports `delay: None, padding: None`, so there is nothing to trim and the decoder emits
   the encoder's whole output — 12288 frames for a 11025-frame source (measured), with the
   tone not starting until about frame 1025. That is roughly **23 ms of priming samples at
   the head of every AAC track**: consecutive AAC tracks do not join sample-exactly, and the
   UI overstates the duration (made worse by the container declaring 12049 frames, itself
   short of the 12288 decoded). Fixing it requires parsing the MP4 gapless/priming boxes,
   which is its own slice; the current behaviour is pinned by a test that names it a
   documented limit so it cannot drift silently.

4. **Gapless trimming validated on the formats that support it.** WAV and FLAC decode to the
   source's 11025 frames and the FLAC output is **bit-identical** to the WAV output; MP3 is
   trimmed to the same frame count with the same onset. These are the claims ADR-0005 needs;
   they are now measured, not assumed.
