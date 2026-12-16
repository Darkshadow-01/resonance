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
   **The list is now enforced, not merely recorded** (slice 20, 2026-10-17): `deny.toml` at
   the repo root carries these as `cargo deny check licenses`'s allow list, and CI runs it as
   the `cargo-deny` job. The allow list stays permissive-only — `LGPL-2.1-or-later` appears in
   two crates' `MIT OR Apache-2.0 OR LGPL-2.1-or-later` expressions and cargo-deny satisfies
   the `OR` with the MIT branch, so a future crate offering _only_ LGPL fails the gate rather
   than silently joining the graph.

2. **No Opus (corrected).** `decode.rs` cannot decode Opus, and neither symphonia 0.5.5
   (pinned) nor 0.6.1 ships a `symphonia-codec-opus`. The concrete consequence: a Navidrome
   `format=opus` transcode is **unplayable** by this engine, so Opus must not be offered as a
   transcode target on a client that uses it. Adding Opus means a different decoder
   (`libopus`/`opus` bindings) or a future symphonia release; it is its own decision, not a
   feature flag. The previously listed "Opus, AIFF" set was aspirational and is corrected
   above to the codecs the build actually contains. **Slice 20 (2026-10-17) makes the
   consequence survivable without adding a decoder:** a track whose bytes this build cannot
   decode is re-requested from the server as `format=mp3` — the `stream://…?transcode=1`
   flag, parsed in `stream_protocol.rs` and honoured by `mint_stream_url_with` in
   `subsonic_client.rs` — so an Opus library plays through the server's transcoder while Opus
   stays a non-native, unadvertised format (`src/lib/services/formats.ts` derives the
   advertised list from the engine's decoded set, so re-advertising Opus is now a type error).
   The client also _names_ the format whenever it asks for a transcode: a server given
   `maxBitRate` alone transcodes to its own configured default, which can be Opus — the one
   codec we cannot play.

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
   documented limit so it cannot drift silently. (Fixed — see the ticket 47, part 1 amendment at the
   end of this document.)

4. **Gapless trimming validated on the formats that support it.** WAV and FLAC decode to the
   source's 11025 frames and the FLAC output is **bit-identical** to the WAV output; MP3 is
   trimmed to the same frame count with the same onset. These are the claims ADR-0005 needs;
   they are now measured, not assumed.

## Amendment — slice 19c (2026-10-15): seeking, and the byte layer under it

Written when `audio/source.rs` and `decode.rs`'s seek path landed. The Decision above lists
`source` as "reqwest range requests, a ring buffer, gapless prefetch of the next track"; the
first two exist behind the trait below, the third is placed with the gapless rule in 19f, and
the HTTP implementation is placed with the controller for the reason in item 5.

5. **The byte layer is a trait, not a `reqwest` call (refinement).** `source.rs` defines
   `RangeFetcher { byte_len, read_range }` and `BlockSource<F>` adapts it to `Read + Seek` +
   symphonia's `MediaSource`. The implementation that talks to Navidrome lands in 19f, because
   it must mint its URL through the app's existing auth path, reuse `stream_protocol`'s
   hardened client (timeout, cross-host redirect blocking) rather than a second one, and run
   on a thread that is allowed to block. Keeping the trait here also means the byte layer is
   testable with no network at all — which is how this slice was verified.

6. **Prefetch of the next track is not a `source` concern (clarification).** Deciding _what_ to
   prefetch _is_ the gapless rule (consecutive album track, user skip, end of queue), which
   lives in `dsp`; it also needs a second decoder. It therefore lands with the controller in
   19f instead of being guessed at in the byte layer.

7. **Seeking is sample-accurate where the container is honest (validated).** All four committed
   fixtures declare the same time base (`1/44100`), and `seek_to_seconds` (container jump plus
   decode-and-discard of the gap) lands on the requested frame exactly. Verified against a
   **monotonic ramp** rather than the committed 440 Hz tone: 2205 samples of that tone is
   exactly 22 cycles, so a decoder 2205 frames out of place still compares equal to the source
   and a careless test would pass while the position was wrong. On the ramp, every sample after
   a seek equals the source from that frame onwards — for WAV, FLAC and MP3 alike (MP3's seam
   differs by under 1e-3 of full scale, the expected overlap-add rounding at a lossy seek).

8. **AAC-in-MP4 defects also appear on the seek side (corrected, cross-ref item 3).** Clamping
   "seek to the end" against `total_frames` lands **239 frames (5.4 ms) short of the real end**,
   because the container declares 12049 where the decoder produces 12288 — the same
   under-declaration as item 3. And a seek into AAC **rings for one frame**: the timeline is
   right and the output is bit-exact from 1024 samples in, but the first ~768 samples are not
   the source's and they **overshoot** it — peak **0.6109** against the tone's **0.5000** (0.87 on the
   current fixture, re-measured after part 1's head trim shifted the tone's phase at the seam) — so a
   seek is audible as a click on AAC. The fix is to discard the first codec frame after an AAC
   seek, not to distrust the reported position. Both are pinned by tests that fail on purpose
   when fixed, and both are in ticket 47 with the priming defect, since one piece of work
   addresses all three. (Both are fixed — see the ticket 47, part 1 amendment for the priming defect and
   the part 2 amendment for the seek warm-up, at the end of this document.)

9. **A short read is not an end of stream (hardening).** `BlockSource` rejects a range response
   that is shorter than requested unless it reaches the declared end, returning
   `SourceError::ShortRead` instead. Silently accepting a truncated response is how a player
   ends a track early, and it is the failure mode hardest to attribute afterwards.

## Amendment — slice 19d (2026-10-15): output, and what the device actually asks for

Written when `audio/output.rs` landed. The Decision above says `output` is "cpal — ALSA/PipeWire
on Linux, AAudio on Android" behind the uniform device interface cpal provides; that holds, with
the cost and the numbers below.

10. **cpal is not a free dependency (cost, corrected).** It is Apache-2.0, but on Linux it
    links ALSA: building Resonance now requires `libasound2-dev`/`alsa-lib-devel`, and Android
    pulls `oboe`/`jni`/`ndk`. **Verified by linking, not by assuming:** `cargo build --target
aarch64-linux-android --lib` produces `libresonance_lib.so` whose `NEEDED` entries are
    `libandroid`, `liblog`, `libdl`, `libm` and `libc` — **no `libc++_shared.so`** — and which
    has **zero undefined `std::__ndk1` symbols**. oboe's **static** C++ runtime (cpal's default)
    is therefore linked in completely: nothing extra to package, and no symbol left to fail at
    load time. cpal's `oboe-shared-stdcxx` feature is only needed if something else in the app
    links libc++ shared. **(Corrected — see items 73–81: this check looked for `std::__ndk1` and
    missed 22 C++ ABI symbols, which were undefined in the linked `.so`. The static runtime was
    _not_ linked completely; the first repair of that crashed the app at launch on a phone (`-L`
    turned `-lc` into `libc.a`), and the repair that ships passes the two archives to the cdylib link
    directly — no `-L` at all. Both the load and the run are now measured on a device, and the
    missing Android initialisation the engine still needs is item 80.)**

11. **The device's own format wins, and it is negotiated (clarified).** `AudioOutput::config`
    reports the device's sample rate and channel count, and all ten of cpal's sample formats
    are accepted rather than only `f32` — the ALSA default through PipeWire is often `S16_LE`.
    The resampler (19e) exists to meet that rate; the track's rate is not assumed to be the
    device's.

12. **Measured on this machine: 2162 frames per callback (≈ 49 ms).** PipeWire behind ALSA's
    `default` at 44.1 kHz stereo gave 9 callbacks in 400 ms. Two consequences: the ring must
    hold at least a couple of periods or the first callbacks underrun, and a pause, seek or
    track change is at best one period from being audible. Requesting a smaller period is a
    latency/dropout trade that needs its own measurement on real hardware, so it is ticket 51
    rather than a guess in `StreamConfig`.

13. **Clipping at the device boundary is saturating, not wrapping (validated).** The EQ and
    ReplayGain stages can push a sample past ±1.0; the conversion to an integer device format
    clips (`1.5 → i16::MAX`) instead of wrapping to the opposite sign, which would turn a loud
    passage into a full-scale click. Pinned by a test rather than trusted to the cast.

## Amendment — slice 19e (2026-10-16): resampling, and the delay that is not where the docs say

Written when `audio/resample.rs` landed. The Decision above says `resample.rs` is "rubato, to
match the device rate"; that holds, with the version choice, the licence, and the one measured
correction below.

14. **rubato is pinned to 0.16.2 with `default-features = false`, and that is a decision, not
    staleness.** 0.16.2 is **MIT** — the licence this ADR claimed for rubato, so that line
    stands as written. 5.0.1 (MIT OR Apache-2.0) routes every buffer through the `audioadapter`
    crate and pulls four more always-on crates (`audioadapter`, `audioadapter-buffers`,
    `visibility`, `windowfunctions`) plus an MSRV of 1.87, for a buffer model this interleaved
    `f32` pipeline does not use. Turning the default `fft_resampler` off drops `realfft` and
    `num-complex` too, because streaming playback wants the sinc resampler and not the
    block-oriented FFT one — the whole tree is then rubato + `num-traits` + `num-integer`, three
    licences to vet rather than nine. The wrapper is the seam, so the version is swappable
    without touching the engine; there is no evidence yet that would justify the larger tree.

15. **44100:48000 is exactly 147:160, and the resampler moves the frame count and not the pitch
    (measured).** 11025 frames of 440 Hz at 44.1 kHz (0.25 s, 110 cycles) become exactly 12000
    frames at 48 kHz, and 12000 frames at 48 kHz become exactly 11025 at 44.1 kHz. The cycle
    count stays 110 in both directions and the peak stays within 0.5%, which is what separates
    real resampling from relabelling the rate — a relabel would leave 11025 frames and 110
    cycles, and a wrong ratio would show ~120 cycles. Both directions are test assertions.

16. **The delay is at the _end_, not the front — and trimming the front is a real bug
    (corrected).** rubato's `SincFixedIn` emits output that is **already aligned** with the
    input: an impulse at input frame 0 peaks at output frame 0–1. It also already drops its own
    filter warm-up — the first call emits 1788 frames where later calls emit 2048 at a ratio of
    2, a difference of 260. What it does _not_ do is emit the last `output_delay()` frames; it
    stops short by exactly that, because the filter needs that much extra input to produce its
    final samples. rubato's README prescribes skipping `output_delay()` frames off the front,
    which is correct for its bulk API and wrong for a live stream: doing that shifted the whole
    stream early by the filter delay. **Measured with a step at exactly 0.5 s:** it landed at
    43844 instead of 44100 (256 frames early, 5.8 ms) at 44.1→88.2 kHz, 23861 instead of 24000,
    and 21933 instead of 22050. The fix is to trim nothing and let `flush()` fill the tail by
    feeding zeros; the same step now lands within 2 frames of the ideal on 44.1→88.2, 44.1→48,
    48→44.1 and passthrough, and that is a test. This is the one item in 19e that a test caught
    rather than confirmed.

17. **The output length is `frames * ratio`, and the flush is what makes it so.** Pumping zeros
    through at the end, 8192 frames at 2× come out as exactly 16384, and 11025 ↔ 12000 round-trip
    exactly; the frame count is asserted against `round(frames * ratio)` for four rate pairs.
    Without the flush every track would be `output_delay()` frames short — 5.8 ms missing off the
    end at 1:2 — which is exactly the hole a gapless seam cannot have.

18. **Both edges of a stream are physics, and the interior is the claim (measured).** A constant
    that starts abruptly reads **half level at its first sample** (measured 0.126 where 0.25 was
    expected), because the filter has no input before frame 0; the last `output_delay()` frames
    are the ring-down of the zero-padding that pushed them out. In between, 0.25 is held over
    16384 frames to within 0.2%, with a measured DC gain of **−0.0001 dB and a 0.004 dB ripple** —
    the polyphase filterbank's own DC ripple, not an error to tune away. The test asserts the
    interior and names both edges rather than papering over them.

19. **Because `flush()` pads with zeros, a gapless seam must not flush.** That ring-down is the
    right way to end a _stop_ and the wrong way to end a _track_: at an album seam the engine
    (19f) must keep feeding the next track's samples through the same converter, or every seam
    gains a ~3 ms fade. Recorded here and in the module docs so 19f cannot miss it.

20. **Channel-count conversion is deliberately absent (deferred).** `Resampler` preserves the
    channel count; it does not map a mono track onto a stereo device or downmix 5.1 to stereo.
    That is a policy rather than arithmetic — a downmix is lossy and a duplication changes level
    — so it belongs to the engine that knows the track from the device, and is ticket 52.

## Amendment — slice 19f-a (2026-10-16): channel mapping, and the levels it is allowed to change

Written when `audio/mix.rs` landed. 19e exempted channel conversion from the resampler and named
ticket 52 as where it would go; this is that ticket, and the first sub-slice of the 19f engine
(which is not one commit's work — see the staging note below).

21. **It is a module of its own because it is policy, not arithmetic.** `resample` has one right
    answer per input: the sampling theorem decides what the samples between two rates are, so it
    can be judged by "is the signal the same signal". Channel conversion has no such answer. A
    mono track on a stereo device could be duplicated at unity, halved, or panned; a 5.1 file
    could lose its centre at −3 dB or its LFE entirely. Putting those choices inside a resampler
    would be the hidden decision this ADR exists to prevent, so `mix.rs` applies a policy it is
    _given_ and refuses to guess — the same reason 19a (`dsp`) is a separate module. It stays out
    of the app for the same reason as its siblings: no `AppError`, no toast strings, no device.

22. **Two rules, and both are about not inventing level (measured).** mono → stereo **duplicates
    at unity**, not at 0.5 — a mono file must not arrive 6 dB below the same music in a stereo
    file — and the measured level change is **0.00 dB exactly**, because the output samples are
    the input samples. stereo → mono **averages**, `(L + R) / 2`, and the measurement separates
    the two cases that matter: a correlated pair (L == R, i.e. anything centred) comes back
    **bit-identical to the mono source, 0.00 dB exactly** — `(s + s) * 0.5` is `s` in binary
    floating point — while a hard-panned signal (one channel silent) drops to **−6.02 dB**. That
    −6 dB is not a defect to tune away: the alternative, summing at unity or weighting by 1/√2 to
    preserve power, boosts the correlated case 3 dB into the clipper. An out-of-phase pair
    cancels to silence under _any_ of these rules, so it is pinned as a property of the material
    (peak < 1e-7) rather than left to be rediscovered as a bug report.

23. **Anything that is not 1↔2 is refused, not truncated (ticket 53).** A surround downmix needs
    the channel _layout_ — which of six channels is the centre, whether the LFE belongs in a music
    mix, and what a device wanting more channels than the track has should receive — and
    `symphonia` reports a layout, not just a count. Truncating 5.1 to its first two channels would
    be wrong audio delivered confidently, so `MixError::Unsupported { from, to }` names both counts
    and stops. That refusal is also the useful signal: an engine holding it can ask the server for
    a stereo transcode of the one file in a library that needs it. Matching counts remain a plain
    copy ([`is_passthrough`]) with no arithmetic at all, the same rule 19e follows for matching
    rates.

24. **19f is staged, because it is the engine and not a module.** In the same way slice 19 was
    split into 19a–19f, the remaining work is 19f-a (this: channel mapping, pure and device-free)
    → 19f-b (the real HTTP `RangeFetcher` over `stream_protocol`'s hardened client, which 19c
    deferred here) → 19f-c (the engine: decode → resample → mix → ring → device, with seeking,
    EQ/ReplayGain, prefetch and ticket 51's ring sizing) → 19f-d (the Tauri command surface and
    the TypeScript `RustAudioController`, desktop first so it can be heard) → 19f-e (the Android
    service and MediaSession of ADR-0006, retiring `NativeAudioController` and the native-audio
    plugin). Each step leaves the app shippable on its own, which is the property the staging
    exists to preserve.

## Amendment — slice 19f-b (2026-10-16): the HTTP byte layer, and the server that ignores `Range`

Written when `src-tauri/src/subsonic_source.rs` landed. 19c's item 5 named three conditions for
this implementation — mint through the app's auth path, reuse `stream_protocol`'s hardened client,
and run on a thread allowed to block — and it meets all three without adding one line of HTTP.

25. **It lives outside `audio/`, because it is the app boundary.** `SubsonicRangeFetcher`
    implements `source.rs`'s `RangeFetcher`, so the core still knows nothing about credentials,
    `AuthConfig` or `reqwest` — which is exactly what made 19c verifiable with no network at all —
    and the URL goes through the same `mint_stream_url` the webview proxy uses, so `u`/`t`/`s`
    are still constructed in one place. It also reuses `stream_client()`, and that is a security
    decision as much as a tidiness one: that client is where the cross-host redirect block and the
    long timeout live, and a second client would be a second chance to get SSRF hardening wrong.

26. **The byte layer stays synchronous, and the blocking precondition is stated rather than
    assumed.** symphonia's `MediaSource` is `Read + Seek`, so a decoder that reads a header
    between two seeks cannot await; the async fetch is therefore bridged with
    `tokio::runtime::Handle::block_on`, which means `read_range` must be called from a thread that
    is allowed to block — the engine's decode thread — and never from inside a runtime's async
    context. Tokio panics in that case instead of deadlocking, which is the failure to want: a
    decode thread blocked forever would look exactly like a slow network.

27. **One probe decides everything, and a whole small track costs two requests (measured).**
    `bytes=0-0` is the question: `206` means the server honours ranges, and the total length comes
    out of `Content-Range`; `200` means it ignores them and the body it just sent _is_ the whole
    track. Against the four committed fixtures the ranged path takes **exactly 2 HTTP requests**
    each — the probe plus the single 64 KB block that holds the file — including MP4, whose sample
    table is at the _end_, because that tail seek lands inside the block the cache is already
    holding. Two requests per track is the block cache doing its job; one request per decoder read
    is what it was built to prevent.

28. **The buffered fallback is not defensive politeness — without it MP4 cannot open (measured).**
    With `Range` disabled at the server, the same fixtures still decode **sample-identically to the
    file path**, at **exactly 1 request** (the probe, whose 200 body becomes the source). This is
    the case that makes the fallback mandatory rather than nice: an MP4 keeps its sample tables in
    a trailing atom, so symphonia seeks to the end of the file before it can decode the first
    frame, and a transport that cannot be seeked cannot open the file at all. The cap on that body
    is the same 64 MB the webview proxy already allows, so a non-seekable server behaves as it
    does today rather than worse.

29. **Two rounding rules, both there to prevent silently wrong audio.** A `206` **wider** than the
    window asked for is trimmed to it (servers may coalesce ranges), and a `200` is **never**
    trimmed — treating it as a window would serve the track's first `wanted` bytes as if they were
    the bytes at `start`, i.e. wrong audio delivered confidently. The window's end is clamped to
    the last byte that exists, so a block read at the end of a track is an ordinary `206` and not a
    `416` a server may or may not send. An unparseable `Content-Range` is an error rather than a
    guessed length, and a `416` (an empty track) stays an error rather than becoming a silent
    empty read — an empty read is indistinguishable, downstream, from a zero-length track.

30. **A failed probe is reported, not remembered.** `byte_len()` cannot return an error, so a
    failed probe answers "unknown length" and the read that follows raises the real one; nothing
    is cached on failure, so a transient outage does not harden into a permanent unknown length.

31. **Two things were fixed in the fixtures rather than worked around in the code.** The shared
    range stub answered `206` only for offsets **above** zero, so a `bytes=0-0` probe looked like a
    server that ignores ranges — the slice's central decision would have been untestable against a
    stub that misreported the protocol, so it now answers `206` for an honoured range at any
    offset, which is what a real server does. And symphonia detects all four formats **without an
    extension hint** (they are opened with `None`): the HTTP path does not need a
    `Content-Type`→extension mapping, which is one less thing for 19f-c to get wrong.

## Amendment — slice 19f-c (2026-10-16): the engine, one thread and a ring

Written when `audio/engine.rs` landed. The Decision above said the engine would be
`RustAudioController`, replacing the webview element and the native-audio plugin; what landed is
the Rust half of that, with the Tauri surface and the TypeScript controller still to come (19f-d).

32. **Two threads, and that is the whole concurrency story.** `cpal::Stream` is `!Send`, so
    whoever creates it must also drop it; the engine thread therefore **creates** the output from a
    factory rather than receiving one, and owns it for its life. That same thread owns the decoder,
    the resampler and the ring's write side, so the pipeline has exactly one owner, and the two
    threads meet only at the ring. A separate decode thread and output thread would have been a
    second place for a partially-built pipeline to live, for no gain — the device's own callback
    thread is already the second thread that matters.

33. **A volume slider is heard immediately because volume is applied at the consumer, not
    upstream.** The ring holds three quarters of a second of audio; a gain applied before it would
    arrive that much later, which is the difference between a slider that feels attached and one
    that feels laggy. So the producer applies it: one atomic load, one multiply per sample, no
    lock, no allocation. The split with ReplayGain is the _reason_ rather than the mechanism —
    per-track gain is constant for the whole track and the ring is cleared at every track change,
    so it belongs in the pipeline; volume belongs to the listener and must move while audio is in
    flight. Equaliser gains go the same way in 19f-c2, for the same reason.

34. **The producer never blocks, never allocates, and counts its own underruns.** `try_read`
    returning `None` (the decode thread holds the lock) and a short read are the same thing from
    the callback's side: render silence rather than wait, because the thread has a deadline. Every
    short read increments a counter, and that counter is the measurement ticket 51 asks for — the
    number that says whether the ring is the right size, taken from the device rather than argued
    about.

35. **The ring is sized from the device it feeds, and its target is a jitter budget rather than a
    latency one.** `sample_rate × 750 ms × channels`, floored at one 2048-frame chunk because a
    ring smaller than the engine's own pass could never take a whole one. At 44.1 kHz stereo that
    is **66150 samples**. Nothing has to be small for responsiveness: a seek clears the ring, and
    volume does not live in it. 19d's `BufferSize::Default` stands unchanged — the period is still
    unmeasured on Android and is still ticket 51.

36. **A seek rebuilds the resampler instead of resetting it.** A resampler holds up to a chunk of
    audio it has not handed back, and after a jump those samples belong to the position that was
    just left; dropping the converter is the only correct thing to do with them, and it has no
    other state worth keeping. There is no `reset` for it to use and none was added — the test
    proves the property directly by comparing a seeked pipeline against one that never played the
    old position, sample for sample.

37. **Progress reports what is being heard, not what has been decoded.** The decoded position runs
    up to a jitter budget ahead of the speaker, so the engine subtracts what is still in the ring:
    the ring's device frames convert to seconds at the device rate, which is exact because
    resampling preserves duration. Measured in the fake-device test: with the whole 0.25 s track
    decoded and buffered and nothing consumed, the position reads **0.00 s**, not 0.25 s.

38. **It plays, measured on this machine.** The whole chain — HTTP range fetch → block cache →
    symphonia → channel mapping → 44.1→48 kHz sinc resampling → ring → cpal → the device — played
    the committed fixture to the real output device: **`44100 Hz, 2 ch`, 1 underrun** (the first
    period, before the first chunk had arrived), ending at exactly 0.25 s. With a device that
    never consumes, the same path is measured at **12000 device frames (±1%)** from 11025 frames at
    44.1 kHz, every frame duplicated L == R, peak preserved above 0.45; and against a device that
    matches the file exactly, the output is **bit-identical** to a plain decode — a no-op
    conversion that is actually a no-op.

39. **19f-c is itself staged.** 19f-c1 (this) is the chain, the threads, the ring, the transport
    and volume at the consumer. 19f-c2 is ReplayGain and the EQ in the chain, plus gapless
    prefetch and crossfade — which the webview path already does, so 19f-d must not swap the
    desktop controller onto the engine until c2 lands, or the swap is a regression. That ordering
    is a correctness requirement, not a preference.

## Amendment — slice 19f-c2-a (2026-10-16): the two kinds of gain

Written when ReplayGain and the equaliser were wired in. 39 said 19f-c2 would be one step; it is
two, because the two halves have different failure modes — a gain in the wrong place is a
latency defect, and a gapless seam in the wrong place is an audible one.

40. **The dividing line between the gains is dragged versus toggled, not per-track versus
    global.** 39 stated the split as "per-track in the pipeline, listener-level at the
    consumer", which described the outcome without naming the rule, and the rule is what decides
    the next case. It is: **a control the user drags must be applied at the consumer**, because
    the ring holds 750 ms and an upstream gain arrives that much later — volume, and now the ten
    EQ bands, which is why the EQ moved from "the pipeline stage 19a built" to the audio thread.
    **A setting that is chosen once per track belongs in the pipeline**, where the samples are the
    track's own: ReplayGain is resolved into one multiplier at `load`, never moves while the track
    plays, and the ring is cleared at every track change anyway. Both halves are load-bearing in
    both directions: a dragged control behind the ring is broken, and a per-track constant in the
    audio thread would be control-plane traffic the audio thread has no reason to carry.

41. **The equaliser's control plane is ten atomics and a dirty flag, not a command.** Same reason
    as volume, one layer down: a slider sent through the command channel would wait behind a
    decode pass and then behind whatever is in the ring. The **acquire/release** pair around the
    flag is load-bearing rather than ceremonial — the writer sets the flag _after_ the ten gains,
    so a reader that sees the flag sees every gain written before it. Relaxed on both sides would
    be a real bug, not a theoretical one: the audio thread could rebuild coefficients from a
    mixture of two presets and never look again, because the flag is clear and nothing else will
    change. Coefficients are rebuilt only when the flag is set, so the steady state is one atomic
    load per period. `Eq::process_interleaved` is new for the same reason the control plane is —
    a caller has a device buffer, not a frame — and it is pinned to the frame API by a test that
    the two produce **exactly** the same samples, because otherwise the same audio would sound
    different depending on the buffer size it arrived in.

42. **A reset _counter_, not a reset flag, for discarding filter memory.** A seek or a track
    change clears the ring, but the biquads are still ringing from audio nobody will hear again,
    and that ringing lands on the new position — a click at the exact moment a listener is
    listening for one. The counter is what makes two resets in quick succession not collapse into
    one. The property is measured rather than asserted: a +12 dB 1 kHz band fed a tone and then
    silence has a tail above 1e-4, and after a reset the tail is **exactly 0.0**.

43. **Clip prevention is measured through the chain, not in the settings type.** The ReplayGain
    1.0 rule — `peak × gain ≤ 1.0` — is a claim about samples, so it is checked on samples: a track
    tagged +12 dB whose peak is 0.5 is multiplied by exactly 2.0 and lands at or below full scale,
    while the same tag with prevention off overshoots it. That overshoot is the loud passage that
    would clip at the device's saturating conversion, and it is now a number in a test rather than
    a sentence in a spec. The resolved gain comes back in `TrackInfo::gain_db` so a UI can show
    what was actually applied rather than recomputing it — the ceiling depends on the peak the
    server supplied, which the caller does not have.

44. **The wiring is proved by making the test the device.** `NullOutput` can show the engine
    produced the right samples but cannot show that the gains the engine set reach the audio
    thread, because it drops the one object that reads them. `RecordingOutput` hands the producer
    back to the test, so the whole control plane is measured end to end through the engine's own
    producer: unity volume with a flat EQ measures the ring's own **0.5**, volume 0.5 measures
    **0.25**, and a +12 dB 500 Hz octave lifts a 440 Hz tone — each on the following period, with
    no re-decode and nothing waiting behind the ring. On the real device the same engine still
    plays the fixture end to end (**44100 Hz, 2 ch, 1 underrun**).

45. **What is deliberately absent.** The **settings surface** — preference keys, presets, the
    ReplayGain mode turned into these settings from the tags the server already sends, and the
    readout — is ticket 54: the engine can do all of it today and the app cannot ask it to. And
    gapless prefetch plus crossfade is **19f-c2-b**, which needs one engine API the controller
    owns — "here is the next track" — so the controller keeps deciding _what_ comes next and the
    engine keeps deciding _how_ two tracks join.

## Amendment — slice 19f-c2-b-1 (2026-10-16): the gapless seam

Written when the seam landed. 19f-c2 turned out to be two slices rather than one, in the order
that matters: the seam is what 19f-d needs before it can swap the desktop controller (the webview
path already joins tracks), and a crossfade is a transition _on top of_ a seam that must already
exist — c2-b-2 is the crossfade.

46. **A seam needs a third state, not a bigger function.** `Pipeline::next_chunk` used to end the
    track in one step: decode returns nothing, flush the converter, report the end. That single
    step is exactly what a gapless seam cannot do, because flushing zero-pads the tail and hands
    the next track a cold filter. So the chain now reports three things — `More`, `Exhausted` (the
    decoder is done but the converter still holds audio and must not be flushed), `Ended` — and
    the **caller** decides which comes next, because only the caller knows whether a next track
    exists. `finish` flushes; `adopt` hands the chain over. Splitting the decision out of the
    chain is the whole change: the chain cannot know about a queue, and the engine cannot know how
    two tracks flow through one filter.

47. **The controller decides what is next; the chain decides how the two join.** `queue_next` is
    the entire gapless protocol: the caller names the next track, and the chain keeps the resampler
    and the channel mapper across the boundary. The claim is measured rather than described — with
    a rate conversion in the path (44.1 kHz to 48 kHz), a chained pair is **bit-identical** to
    resampling the two files as one stream, tail included; a seam that flushed and restarted the
    filter cannot be, and the test says so in one comparison. `queue_next` opens the container (the
    fetch and the probe) while there is still a track to play, so the seam itself costs a decoder
    swap, and nothing is pre-decoded into a buffer: prefetching _audio_ would mean a second
    decoder's worth of state for a joiner that is already free.

48. **A rate or channel change cannot flow through one converter**, so the old one is flushed —
    its tail zero-padded — and a new one built for what follows. Measured exactly, not
    approximately: the first track comes out as a standalone flush produces it, and the second
    comes out **verbatim** (a 48 kHz track on a 48 kHz device needs no conversion at all), so the
    seam neither loses nor invents a sample. The price is the converter's zero-padded tail, a few
    milliseconds and no silence, and it is a stated limit rather than a hidden one — a mixed-rate
    album is rarer than the case it would otherwise break. That test also settled a number worth
    keeping: this fixture's length at 48 kHz is **12001** frames, not 12000, because
    `11025 × 48000/44100` is `12000.000000000001` in f64 and the flush ceils what it owes — which
    is why c1's whole-track claim was already "12000 ± 1 frame", and why nothing new asserts an
    exact 12000.

49. **A seam is invisible to the state machine, so it needs a counter.** The engine is `Playing`
    before and after; what moves is the duration, the position and a new `track_generation`.
    Measured on the real device: two 0.25 s tracks joined with **1 underrun** — the same count as
    one track alone, i.e. the seam itself added none, so it is a join and not a stall — and at the
    end the position is the _second_ track's. Two limits are stated with it. First, the seam is
    reported when it is **produced**, up to one ring-depth (750 ms) before it is heard; the
    position clamps at zero across that overlap rather than running into the previous track's
    tail, and the audible-clock refinement — report the previous track until its tail has drained
    — is **ticket 55**. Second, a flag the caller can read has to be true _now_: `clear_next` and
    `stop` clear it on the caller's side as well as on the engine thread, because a command takes
    time to land and a flag that still says "something follows" after a stop is a lie the caller
    can read. A test found that one.

## Amendment — slice 19f-c2-b-2 (2026-10-16): the crossfade

Written when the crossfade landed, and it is the last of c2: the seam exists, and a fade is a
transition on top of it. c2-b-1 joined two tracks at the moment one _ended_; this one starts the
join earlier, which is the whole difference between a fade and a cut.

50. **One converter processes one stream, so the incoming track gets a whole chain of its own.** The
    incoming track cannot borrow the outgoing chain's resampler — that resampler is holding a
    partial block of the _other_ stream, and a filter cannot hold two streams at once. So the next
    track is opened as a complete `Pipeline`: its own decoder, its own ReplayGain, its own channel
    mapper, its own resampler. The two meet only at the **device's** rate and channel count, in
    `Pipeline::mix_crossfade`, and nowhere earlier. That is not only a constraint; it is what puts
    the mix **before** the consumer's equaliser and volume in the signal path, so a dragged control
    moves the whole blend rather than one side of it.

51. **The mix is a lead pair, not a call and response.** Each side keeps a device-rate lead buffer
    and a pass mixes `min(old, new)` frames, so a short pull on one side cannot truncate the other;
    `old_done` lets the envelope ride the incoming track alone when the outgoing one runs out first;
    and the envelope is ticked **once per frame**, never once per pass, so the fade lasts the length
    the caller asked for however the pulls happen to divide. Measured on 48 kHz passthrough — two
    1.5 s tracks and a 1 s fade, so the only arithmetic left in the output is the envelope itself —
    the output is **exactly `total` samples**, the outgoing track's last half-second is _gone_
    (keeping the tail would give `2 × total`), the mix matches the equal-power envelope recomputed
    in the test at points across the fade, and after the envelope is spent the incoming track is
    handed over **sample for sample**, with no level offset left behind.

52. **The envelope's length is exact, and a pull must not overshoot it.** This is the slice's real
    find, and the sample-for-sample assertion above is what caught it. The fade's final _pass_
    over-ran the end of the envelope, and `cos(π/2)` in `f32` is ≈ **−4.4 × 10⁻⁸** rather than
    exactly 0 — so the last few frames of the "handover" still carried a **3 × 10⁻⁸** residue of the
    outgoing track (frame 48014 read `0.46771237` where the incoming track has `0.4677124`).
    Inaudible, and not a handover. A pass is now capped at the envelope's remaining frames. The
    assertion was rewritten too: comparing two 24 000-sample slices with `assert_eq!` prints a wall
    of numbers that says nothing, so it now names the **first** offending frame.

53. **The fade starts before the track ends, and the change is reported when the fade is over.** The
    trigger sits in `fill_pending` and is checked on **every** pass rather than at exhaustion — that
    is what makes it start early enough to be a fade — for a `Transition::Crossfade` with a clamped
    length above zero, and **only when the container declares a length**: a track with no declared
    end has no moment to start a fade, which is the same reason the gapless rule refuses to fade a
    stream, so a stream joins seamlessly instead. Measured end to end (2 s tracks, a 1 s fade, and a
    device that actually consumes, because otherwise the producer merely stalls against a full
    ring): the second track's first second is _inside_ the fade, so the total played is
    **`2 × frames − rate`** within one chunk, `track_generation` moves **once**, `has_next` goes
    false, and the position at the end is the second track's own **2.0 s** rather than a
    continuation of the first one's. The change is reported where `mix_crossfade` swaps
    `*self = *incoming.chain`, i.e. at the **end** of the fade — so the duration the status reports
    is the incoming track's — and `report_track_change()` is extracted so the seam path and the fade
    path report the same three things. The incoming chain keeps its resampler tail, so the ordinary
    end-of-track rules still apply to it afterwards; the outgoing track's remainder is **dropped**,
    because that tail is exactly what a crossfade is for.

54. **A hard cut is refused rather than guessed.** `EngineError::NotASeam`:
    "a hard cut is not a seam: load the track instead of queueing it". A hard cut is not a seam at
    all — it is what happens when a track is **loaded** while another plays — so a queue cannot
    express it, and both alternatives are lies: silently fading it would be audio nobody asked for,
    and silently ignoring it would be a no-op nobody can see. `Engine::queue_next` now carries the
    transition and the fade length, so the caller's gapless rule travels with the track it applies
    to instead of being re-derived here. A crossfade that clamps to zero seconds is the other half
    of the same honesty: it is not a fade, the queued track is simply kept for the seam.

55. **"The decoder had audio" is not "the buffer is non-empty", and the fill loop is bounded.**
    `push_device_chunk` returns a bool whose meaning is the first of those: the resampler holds a
    partial block back, so a chunk can produce **no** samples and still not be the end of the track,
    and confusing the two would end a track at a buffer boundary. Because a crossfade can pull from
    two chains that each hold a block back and hand back nothing at all, the fill loop can no longer
    be `while pending.is_empty()` — it is bounded by **`MAX_FILL_PASSES = 4`**, so "produced
    nothing" becomes the caller's back-off instead of a spin.

## Amendment — slice 19f-d-1 (2026-10-16): the app can ask the engine to play

Written when the Tauri commands and events landed, which is the first half of 19f-d: the engine was
complete and **invisible**, so this is the surface that makes 19a–19f-c2 reachable from the app.
Rust-only; the TypeScript controller and the selection are 19f-d-2 and 19f-d-3.

56. **A Tauri command body runs on the async runtime even when the function is not `async`.** This is
    the fact the module is built around, and it is not obvious: `tauri-macros` labels a non-`async`
    command `sync_threadpool`, which reads like a thread pool, but that string is only a _tracing_
    label — `body_async` wraps the call in `async move { … }`, and the IPC resolver hands that future
    to `crate::async_runtime::spawn` (read in tauri 2.11.5's `ipc/mod.rs`). So a synchronous
    command body **blocks an async worker for as long as it runs**. The blocking verbs therefore go
    through `spawn_blocking` — `start` (a device open), `load` and `queue_next` (a network round trip
    plus a container probe each) — while the cheap ones (a channel send, an atomic store) do not pay
    for the hop. Two facts make that safe: the engine thread is a plain `std::thread`, so
    `Handle::block_on` inside `SubsonicRangeFetcher` is legal there (on an async worker it would
    panic), and every `Engine` method takes `&self`, so the `Arc<Engine>` the state holds is cloned
    **into** the blocking task rather than borrowed across it.

57. **The reporter polls, because the engine already publishes in atomics.** `Snapshot::read` is five
    relaxed loads — a lock would be a cost the design already avoided when it put the status in
    atomics — and it runs every **200 ms**, five times a second, which is the cadence the `<audio>`
    element's own `timeupdate` runs at, so a progress bar built for the webview path already looks
    right. The decisions are **pure** (`reports(&prev, &now) -> Vec<Report>`), so the interesting
    parts are tested without a device, an app handle or a sleeping thread: a tick that changed
    nothing sends nothing; **a track change is the generation moving**, and a gapless seam and the end
    of a crossfade are the _same event from outside_ because the state stays `playing` across both;
    `ended` fires on arrival and never twice, or a subscriber that advances the queue would advance
    it twice; `state` carries the whole status so a subscriber that missed the load still learns what
    is playing. The loop itself is fifteen lines — emit, ignore a dead listener, sleep — and the
    emission is deliberately non-fatal, exactly as `sync-progress` treats it: audio is not a response
    to the webview.

58. **The device-open failure is what the fallback is made of.** `audio_engine_start` waits for the
    open and returns its error, so nothing starts an engine that plays silence; 19f-d-3 turns that
    error into a fall back to the HTML controller. The engine's stages survive the crossing, too:
    `AppError` gains **`Playback`**, because a fetch failure is retryable (the queue holds) and a
    format failure is terminal for that track — the split slice 14 introduced for the webview path —
    and collapsing both into `System` would lose it on the way to the UI. An unknown transition name
    is an error rather than a default, for the same reason the engine refuses a hard cut at a seam:
    a typo'd `crossfade` that silently became a gapless seam is a wrong-sounding transition nobody
    can see.

59. **The engine is optional state, and every command says so.** `AudioEngineState` holds
    `Mutex<Option<Running>>`: started lazily by the controller, **replaced rather than refused** on a
    second `start` (a race gets one engine instead of two devices), and its lock's poison is
    unwrapped into the inner value — a panic elsewhere must not turn "no engine" into "no audio at
    all". A command that arrives before the start is answered with "the audio engine is not running"
    rather than a panic. The reporter thread is **detached**, not joined: a shutdown signals it and
    returns, because joining would block the caller for up to one interval to reclaim a thread that
    was about to exit anyway; what the delay costs instead is the device — the engine thread ends when
    its command sender drops, which happens when the reporter's `Arc<Engine>` goes with it. Event
    names are kebab-case, like `sync-progress` and `download-progress`, and they are **constants**
    (`EVENT_PROGRESS`, `EVENT_STATE`, `EVENT_TRACK_CHANGE`, `EVENT_ENDED`) so the TypeScript side of
    19f-d-2 has one spelling to match rather than a literal in two languages.

## Amendment — slice 19f-d-2 (2026-10-16): the controller, and what the player may assume

Written when `RustAudioController` landed: the adapter between the `AudioController` contract and
the twelve commands. It still is not selected by anything (19f-d-3 wires the choice, the fallback
and the transition hand-off), so no behaviour changed — but three assumptions the player makes are
now written down as capabilities rather than left for d-3 to guess at.

60. **The controller advertises what it can do, and the caller stops assuming.** `AudioController`
    gains a set of **optional** members — `appliesReplayGain`, `handlesTransitions`, `setReplayGain`,
    `setEqBands`, `queueNext`, `clearNext`, `onTrackChange`, `onGainApplied` — optional precisely so
    the HTML and native controllers keep a contract that is exactly what it was, with no edit and no
    new obligation. The engine controller answers **true** to the two flags because each one is a bug
    if a caller assumes otherwise: it applies ReplayGain in the pipeline (so the player must stop
    folding `computeGainFactor` into `setVolume`, or the gain lands twice) and it does its own gapless
    seam and crossfade (so the player must hand it the next track instead of warming a second
    `<audio>` element, or two crossfades are layered and only one is measured). The `queueNext`
    capability is the mechanism the plan named: the _caller_ decides, the controller states.

61. **Two ReplayGain consumers, one selection.** The webview path folds a linear factor into
    `volume`; the engine takes dB plus the peak and applies it in the pipeline. Those two must not
    disagree about **which tag the mode selects** — a mode that read `track_gain` on one path and
    `album_gain` on the other would be a level difference nobody could explain — so `selectGain` is
    extracted and both read it; only the arithmetic differs. And it legitimately differs: the
    element's `Math.min(1, factor)` is a limit of the **volume setter**, not a rule about loudness, so
    the engine may normalise a quiet track **up** to the clip ceiling where the webview applied
    nothing at all. That is a real, deliberate, user-visible difference between the two paths, and it
    is pinned by a test that states it rather than left for someone to hear. The extraction also
    caught a live hole in the old path: `peak > 0` admitted `Infinity`, `factor × Infinity > 1` then
    clamped the factor to `1 / Infinity`, and a server sending a nonsense peak produced **silence**;
    the guard is now finite-and-positive, tested through both consumers.

62. **A track change is announced once, and only forwards.** The progress tick carries the generation
    as well as the state event does, so the dedupe has to live in one place — and the rule is not
    "changed" but **"advanced"**: the engine's counter is monotonic (`fetch_add` and nothing else), so
    a value that did not advance is either a repeat from the other event or the reset to 0 that
    follows a `stop`, and reporting that as a new track would have the player advance a queue nobody
    advanced. The first version compared equality and a test caught the reset; the guard is `<=`, and
    the test names the case.

63. **The engine's structured errors land in the buckets slice 14 already defined.** `Playback` is
    `unsupported` — a container this build cannot decode or two streams it cannot join is
    deterministic, and retrying only delays the skip — while `Network` is deliberately **not** matched,
    because it says _where_ a failure happened, not whether another attempt could differ, which is the
    same reading that left a bare "Network error: …" to the text rules. On the state side, a `failed`
    state is reported as an error **only out of `playing`**: a load that fails already came back as the
    command's rejection carrying the structured cause and its bucket, so reporting the state change as
    well would double the retry — the player would retry once and then skip twice, on one failure.

64. **The load is awaited and the transport is optimistic, because the two have opposite latency
    budgets.** `setSrc` is synchronous `void` in the interface, so the await lives in a private `load`
    and a `play()` that beat its own `setSrc` awaits the in-flight load — the engine answers "no
    current track" otherwise, and the caller would only see a pause. In the other direction, `play()`
    and `pause()` set the flag and emit at once instead of waiting up to one 200 ms interval for the
    state event: a transport button that lags a fifth of a second reads as broken. One `setPaused`
    helper is the only emitter, so the state event that arrives later agrees and emits nothing twice.
    Two smaller mappings follow the same "say what is true" line: `onProgress` hands back a real
    unsubscriber and never fires (the engine's ring is device samples, not a downloaded file, so there
    is no byte range to report), and an **underrun** is forwarded as a stall — it is the engine's own
    word for the device having asked for samples the producer did not have, which is the same event
    the element calls `stalled`, and it makes the counter visible rather than a number nobody reads.
    `dispose` releases the subscriptions and shuts the engine down, guarded on having started one:
    a controller that never started must not give away a device that belongs to someone else.

## Amendment — slice 19f-d-3a (2026-10-16): the player stops assuming the element's shape

Written when `player.svelte.ts` learned to branch on the capabilities d-2 declared — and before anything
selects the engine controller (19f-d-3b), so this is the invisible half: the same behaviour as today
under the HTML controller, and the correct behaviour waiting for the engine.

65. **The capabilities are branches, not flags the player reads once.** `appliesReplayGain` changes what
    `applyVolume` sends (never the volume × factor the element path needs, or the track's gain lands
    twice); `handlesTransitions` changes what the prefetch window _does_ (hand the next track over,
    rather than warm a second element) and stops `maybeStartCrossfade` at its first line (two fades over
    one boundary, only one of them measured); `supportsPlaybackRate` reaches the UI rather than being
    absorbed by a controller that ignores the value. The volume calculation now has **one definition** —
    `controllerVolume` — used by `applyVolume`, by the seek duck's target and by the crossfade ramp's
    base, so the three can no longer disagree about which gain has already been applied.

66. **The hand-off replaces warming, and it carries the _queued_ track's own gain.** `PREFETCH_LEAD_SEC`
    (20 s) is now load-bearing for two mechanisms with the same requirement — the hand-off must land
    before the boundary — so it must stay above the longest crossfade a listener can choose (10 s); a
    5 s lead would tell the engine about the next track _after_ its fade should have started, and the
    fade would silently become a seam. That constraint is written where the constant is. The settings
    that ride along are the **queued** track's, not the playing track's: the engine opens the next
    stream at queue time, so remembering one gain per controller and replaying it would apply A's
    ReplayGain to B. `queueNext` therefore takes them as an argument (a refinement to d-2's signature,
    made in the slice that has a caller), and the test asserts a _different_ gain on the queued track
    so the ownership cannot quietly regress. A hand-off the engine refuses is **remembered for that
    track** and not retried on the next 200 ms tick — it is a real fetch and probe, and the boundary
    falls back to the `ended` path either way, which is where a failure becomes visible.

67. **A track change without a load is the advance without the load.** On the element path a boundary
    is an end plus a load; the engine reports a _track change_ with the next track already playing. The
    player's job at that moment is the accounting: record the finished track's play (its position is
    still the last known one, because the controller emits the change before it overwrites the
    position), move the queue pointer, start the new scrobble session, update MediaSession/MPRIS — and
    load nothing. Two honest refusals are built in. If the queue no longer holds a successor, playback
    **stops**: there is no state in which "playing a track the queue does not contain" renders
    correctly. And if the track the engine joined is not the one the queue now points at — the listener
    edited the queue during the fade — the queue's own next is **loaded**, which abandons the fade as a
    cut, because the alternative is not a mislabelled title but a _scrobble filed under the wrong id_.

68. **The engine's held successor is a copy of the queue's decision, so re-reading the queue forgets
    it.** `syncState` — which runs exactly when the queue state is re-read (a removal, a shuffle, a
    repeat change, a jump) — clears it. A `load` clears it inside the engine already, so this is for
    edits that do not reload; the cost is one no-op command per queue mutation, and the alternative is
    a boundary that plays the song the listener deleted. `_prefetch` is deliberately **not** cleared
    there: `playAtCurrent` reads it immediately afterwards, and nulling it would silently undo ticket
    18's "a resolved URL is used as-is" on the element path.

69. **The speed chip is disabled, says why, and reads 1×.** Ticket 57 owns pitch-preserving
    time-stretch; until it lands the engine cannot change rate, and the interface's own contract (d-2)
    says the UI states the limitation rather than cycling a value nothing applies. It reads `1x` under
    the engine even when a rate is stored, because `1x` is what is playing: showing the stored 1.5×
    against a disabled control would claim a rate that is not in effect. The preference itself is left
    alone, so the chip returns to it when the capability does. The reduced-motion rule did not get lost
    on the engine path — it never sees `prefers-reduced-motion`, so the caller folds it into the
    transition it asks for (a crossfade becomes a gapless seam) instead of bailing out as the element
    path does.

## Amendment — slice 19f-d-3b (2026-10-16): desktop selects the engine

The audible half. Everything below is about the one moment that can go wrong quietly: choosing a
controller before knowing whether it can make a sound.

70. **The fallback is a rejection, not a guess.** `RustAudioController.start()` is the only thing that
    can tell us the device is unusable — the engine _returns_ a device-open failure rather than playing
    silence (19f-c1's rule) — so the selection **awaits** it and binds the engine only if it resolves.
    The player therefore never holds a controller that cannot play, and until the device opens it holds
    no controller at all: the store, the queue, the position and the scrobble session all survive that
    window (they are the player's state, not the controller's), so the cost is a few milliseconds of
    "paused", not lost state. When it does fail, the fallback is the **same `<audio>` element that
    shipped before this slice**, plus a warning toast naming the failure and the player now in use —
    silently sounding different from yesterday would be worse than either. The failed controller is
    disposed on the way out: a failed `start()` already releases its own subscriptions, and the dispose
    keeps the rule uniform with 71. The `<audio>` element stays in the layout and stays inert under the
    engine; it is what the fallback binds to.

71. **The selection became asynchronous, so it is sequenced rather than merely guarded.** The old guard
    was one variable (`controllerKind`) because choosing a controller was synchronous. With
    `start()` awaited, a crossing can land while a controller is being prepared: 768px back and forth
    during a device open would otherwise bind a controller the viewport has already left — and, for
    the engine, one that has just taken the output device while the mobile plugin plays into it. A
    monotonic `seq` is captured by each attempt and checked at bind time; a superseded controller is
    **disposed, never bound**. `player.init` still happens exactly once (a `playerBound` flag), because
    `init` is what installs the document/window listeners and the queue hooks — the swap path must not
    re-run it. There is a real overlap window (a superseded engine that finishes opening the device
    holds it until the disposal, one microtask later); it is accepted and documented rather than
    hidden, because the alternative — not disposing — would hold the device for the session.

72. **What the fallback deliberately does not do.** It does not retry in a loop: the guard means one
    attempt per _viewport crossing_, so crossing back to desktop retries with a fresh controller and a
    failed start is never cached (d-2's rule, inherited untouched) — the granularity is a user action,
    not a timer. It does not try the engine again after falling back on the same viewport, so a
    machine that cannot open a device pays one failed attempt per crossing, not a background poll. And
    it does not change the element path: on the `<audio>` controller every branch added in 19f-d-3a is
    inert (`appliesReplayGain`, `handlesTransitions`, the rate flag are all absent), so what plays on a
    fallback machine is behaviour-identical to the release before this slice.

## Amendment — slice 20 (2026-10-17): playback rate, and the fallback that is measured rather than guessed

Two decisions this ADR owed the app, both about _not_ building the wrong thing.

1. **Playback rate is absent on the engine, and the UI now says so by omission.** The engine has no
   time-stretch: `RustAudioController.supportsPlaybackRate` is `false` (item 19f-d-2), and the only
   rate control `cpal` could offer is varispeed — a resample, which shifts pitch. Shipping varispeed
   under a "playback speed" label would be a lie the user hears immediately, and pitch-preserving
   time-stretch is not a flag: it is a DSP dependency (WSOLA/SOLA or a phase vocoder), a mode in the
   resampler, its own CPU budget, and its own latency story. So the real slice is deliberately not
   started here. What changed is the affordance: the transport row used to render a **disabled 1x
   chip** whose only explanation was a `title` attribute — unreachable on touch, and reading like a
   value that is in effect. It is now **not rendered at all** when the controller cannot change rate.
   Absence over dead furniture: a greyed control claims the feature exists and is merely unavailable
   _here_, which is exactly the misreading to avoid on a controller where it can never be available.
   The stored 1.25x/1.5x preference stays a preference for controllers that can apply it (the HTML
   fallback, Android's native player) and is never displayed on a controller that cannot.

2. **The buffered browser fallback is instrumented before anything is built to replace it.** The
   desktop engine is the default path; `HtmlAudioController` is reached only when the engine refuses
   to open a device, and that path fetches each stream **whole-body** through `stream://` (capped at
   64 MB) instead of streaming ranges — the worst playback path in the app, and the reason the
   review's "add a loopback streaming server" item existed. Building that server first would be
   speculative: nobody has measured how often the engine fails to open a device, and the failure
   could be a rarity on one exotic ALSA setup. `recordEngineStartFailure()` now counts it, surfaced in
   the diagnostics panel and export (`engineStartFailures`). **The gate is the number:** a loopback
   server (engine-owned decode feeding a local HTTP stream, so the webview element gets ranges again)
   is worth building when this count is non-negligible across real machines, and not before. Until
   then the fallback keeps its 64 MB cap and its honest behaviour.

## Amendment — Android packaging (2026-10-16): the `.so` ships its own C++ runtime

Written after verifying the Android package the 19f-e track depends on, and revised the same day by
running it. Item 10 claimed this was already true; it was not. The first repair of it measured clean
on every artifact this repository can measure and crashed the app on a phone — which is the more
useful finding, since the second repair is what ships. The device run that caught the first one also
found the engine's missing Android initialisation (item 80) before the ten-day track that depends on
it had begun.

73. **The Android `.so` did not link the C++ runtime completely, and 19d's check could not have seen
    it (corrects item 10).** The freshly linked arm64 `libresonance_lib.so` carried **22 undefined
    C++ ABI symbols** — `_Znwm`, `_ZdlPv`, `_Znam`, `_ZdaPv`, `_ZdlPvSt11align_val_t`,
    `_ZnwmSt11align_val_t`, `__cxa_throw`, `_ZSt9terminatev`, `_ZTVSt12length_error` and its
    `logic_error`/`out_of_range`/`runtime_error` siblings, `_ZTISt13runtime_error`, and the three
    `_ZTVN10__cxxabiv117__class_type_infoE` / `120__si_class_type_infoE` /
    `121__vmi_class_type_infoE` vtables — with `NEEDED` naming only `libandroid`, `liblog`,
    `libOpenSLES`, `libdl`, `libm`, `libc` and **no `libc++_shared.so`**, under **`BIND_NOW`** +
    `-z now`, which means the loader must resolve all of them at `dlopen` rather than on first call.
    **Item 10's check asked for `std::__ndk1` symbols and found none;** that is a _namespace_ prefix,
    and none of these 22 are in it — the operator-new/delete, `__cxa_*` and RTTI names live in the
    global namespace by definition. The claim was reached with a real command and the wrong predicate,
    which is why it is recorded here as a corrected item rather than a new one.

74. **The cause is a `cc`-emitted link line that is half of a runtime, and the two archives are
    separate.** `oboe-sys` compiles oboe from source through the `cc` crate and calls
    `cpp_link_stdlib("c++_static")`, which emits `-lc++_static` and nothing else — its own
    `c++_shared`/`c++_static` branch (build.rs lines 38–42) is commented out upstream. The NDK keeps
    the C++ ABI in its own archive: **all 22 symbols are defined in `libc++abi.a`, and none of them in
    `libc++_static.a`.** A scratch `cdylib` depending on nothing but `cpal 0.15.3` reproduces the same
    22 symbols, so this is the oboe link and not resonance's own code. Two plausible fixes were
    measured and are useless, which narrows the diagnosis rather than being wasted: re-linking
    `c++_static` (rustc dedups native lib directives) and appending `libc++_static.a` by absolute path
    (the wrong archive — and the control that identified the right one) both leave the count at 22.

75. **First attempt: link those two archives as `-l` libraries.** `static=c++_static` then
    `static=c++abi` — the toolchain's order, since libc++ references libc++abi and not the reverse —
    plus a `rustc-link-search` for the NDK's per-triple sysroot lib directory, which is not
    decoration: a `staticlib` is bundled by rustc's own archive step, and that step searches only `-L`
    paths, so without it the build fails outright with "could not find native static library `c++abi`"
    (a `cdylib` gets the archive from clang's sysroot and needs no help). The directory is derived
    from `NDK_HOME` (already required by the Tauri Android build), with `ANDROID_NDK_HOME` /
    `ANDROID_NDK_ROOT` / the target's configured linker as fallbacks, and it is ABI-general: all four
    shipped triples have both archives. **Measured on the linked artifact: 22 → 1, and the one
    survivor is a _weak_ undefined** (`w _ZN5scudo20computeHardwareCRC32Ejm`), which resolves to null
    instead of failing the load; **0 exported `_Z*`** (rustc hides native static-archive symbols from
    the dynamic table), so the statically linked runtime cannot interpose on the platform's private
    libc++ — and the same numbers were re-measured on the `.so` extracted from the APK rather than the
    copy in `target/`. By every measurement this repository had ever made of a `.so`, the problem was
    fixed. It was not; item 76 is what that ordering of items is for.

76. **Static, though the shared runtime is a supported route — because there is one `.so`.** cpal's
    `oboe-shared-stdcxx` feature would make `cc` emit `-lc++_shared`, the `.so` would name
    `libc++_shared.so` in `NEEDED`, and the Tauri CLI carries code to locate and copy that library into
    `jniLibs` — a working path, but it adds a ~1.8 MB library per ABI and a dependency on that copy
    step. With a single shared object the NDK recommends the static runtime, so the archives are linked
    in and the package gets smaller rather than larger. `Cargo.toml`'s cpal comment asserted the
    opposite ("for an app linking `c++_shared`, cpal's `oboe-shared-stdcxx` feature") and now states
    what was measured.

77. **The device says otherwise, and the `-L` is why.** Installed and launched on the attached
    SM-M526B (arm64-v8a, Android 13), the app died at startup: `Fatal signal 11 (SIGSEGV), code 1
(SEGV_MAPERR), fault addr 0x0`, `Cause: null pointer dereference`, with the frames
    `getauxval+28` and `init_have_lse_atomics+12`, both attributed to `libresonance_lib.so` mapped
    from inside `base.apk`. There was **no** `cannot locate symbol` and **no** `dlopen failed`:
    every symbol resolved, and the fault was inside a _copy of bionic linked into our own library_.
    Symbol tables say what a binary defines; only a loader says what it does with it. The NDK keeps
    libc in two directories, and the `-L` this fix added pointed at the wrong one: the _static_
    archives (`libc.a`, `libm.a`, `libdl.a`, and the libc++ ones) live in
    `sysroot/usr/lib/<triple>/`, while the _stub_ shared libraries (`libc.so`, `libm.so`, `libdl.so`)
    live in the per-API subdirectories beside them (`…/<triple>/33/`, `…/<triple>/35/`, …). Ahead of
    clang's own search path, with no `libc.so` in the directory it named, `-lc` fell through to
    `libc.a`. The evidence is in the artifact rather than in the linker's head: the pre-fix `.so` had
    `U getauxval`; the crashing one **defined** it (`T`, at `0x1fd16e0`) and defined
    `init_have_lse_atomics` (`t`, at `0x1fae50c`), with **0 `IRELATIVE` relocations** — and
    `libc.a`'s `getauxval.o`, which is the definition it picked up, reads bionic's `__libc_auxv`. That
    pointer is filled in by the real linker before any app code runs, so the static copy dereferences
    null the first time an ifunc resolver asks a hardware question. The shared link had accepted a
    dynamically resolved `getauxval` all along; it was the _static_ copy that was wrong, and no
    symbol count could tell the two apart.

78. **The fix that ships: pass the archives as raw cdylib link args, and add no `-L` at all.**
    `cargo:rustc-link-arg-cdylib=<abs path to libc++_static.a>`, then the same for `libc++abi.a`.
    The distinction from item 75 is not stylistic — an `-l` library obliges rustc to bundle the
    archive into the `staticlib` output as well, which is why the `-L` was needed in the first place,
    and that `-L` is handed to the **cdylib** link too. A raw link arg is appended to the link this
    crate performs and to nothing else, so no search path changes and `-lc` still finds the stub. The
    archives are resolved to absolute paths at build time and, because a silent miss would ship
    exactly the 22 undefined symbols this exists to remove, **the build now stops** with a message
    naming `NDK_HOME` rather than producing a library that cannot load. **Measured after: 0 undefined
    `_Z*`** — not even the weak `_ZN5scudo20computeHardwareCRC32Ejm`, which no longer appears once
    `libc.a` is out of the link — `U getauxval` restored, **0 exported `_Z*`**, `NEEDED` unchanged,
    and the `.so` 261,981,136 bytes against 264,153,808 for the crashing build and 260,990,296 for
    the one with the gaps.

79. **The claim 19f-e needed is now established on a device, not on an artifact.** The arm64 APK from
    `npx tauri android build --debug --apk --target aarch64 --split-per-abi` installs with
    `adb install -r`, launches, and **stays up** — process alive, crash buffer empty, no
    `UnsatisfiedLinkError` — rendering its signed-in UI. Because the native libraries are packaged
    uncompressed and the loader maps them out of the APK under `BIND_NOW`, a running process _is_ the
    proof that every dynamic symbol resolved and no ifunc resolver faulted at `dlopen`. What item 10
    collapsed, and what item 77 of the first revision had to leave open, is closed: the library loads
    and runs on arm64 Android.

80. **The same session found that the engine cannot open a device on Android yet — a 19f-e problem,
    not a packaging one.** The engine commands are registered unconditionally, so they exist in the
    shipped `.so`, and driving one from the running app (item 81's instrument) returns
    `System("the audio engine is not running")` because `Engine::start`'s thread dies inside
    `CpalOutput::open()` with a panic: `ndk-context-0.1.1/src/lib.rs:72:30: android context was not
initialized`. cpal's oboe backend calls `ndk_context::android_context()` for the `JavaVM`
    (`cpal-0.15.3/src/host/oboe/android_media.rs:18`) and oboe's Java interface calls it again for the
    `Context`, which it hands to `getSystemService`, `getProperty`, `getPackageManager` and
    `getDevices` (`oboe-0.6.1/src/java_interface/utils.rs`) — so **both** pointers are required, not
    just the VM. Nothing initialises them: `initialize_android_context` is called by no crate in this
    dependency tree (it is defined in `ndk-context` and named nowhere else in it), and Tauri's Rust
    side does no JNI of its own — its Android glue is generated Kotlin calling wry's
    `Java_…_Rust_*` externs. The hook is therefore ours, and the natural one is `MainActivity.onCreate`
    (a tracked, hand-owned file) calling a native function that promotes the application `Context` to
    a `GlobalRef` and calls `ndk_context::initialize_android_context(vm, ctx)`. Two consequences are
    recorded here rather than discovered on day five of a ten-day track: that call is `unsafe`, and
    this crate sets `unsafe_code = "forbid"` — which an inner `allow` **cannot** override, so the
    shape of that one function (scope the lint to `deny` with an `#[allow(unsafe_code)]` module, or
    move the init into a small helper crate) is a decision 19f-e must make explicitly — **made on
    2026-10-16, before 19f-e, and recorded in item 82**; and the panic
    is the engine's failure semantics working on a real device, since it killed only the engine thread
    and reached the caller as an error — which is exactly what 19f-d-3b's fallback to the `<audio>`
    element is built on.

81. **How the engine was driven on the device, because the instrument is reusable — and what it still
    cannot settle.** The app is a debug build, so its WebView publishes
    `@webview_devtools_remote_<pid>` on the device; `adb forward tcp:9222 localabstract:…` plus
    Playwright's `chromium.connectOverCDP("http://127.0.0.1:9222")` yields a page whose
    `window.__TAURI_INTERNALS__.invoke(name, args)` calls the real command surface **inside the
    running app** — no UI automation, no test build, no new app code, and it works for any command
    rather than only the engine's. Two details are worth writing down: argument keys are camelCase
    (`{ url, replayGain }`, from a `#[serde(rename_all = "camelCase")]` struct), and a rejected
    command arrives as an object (`{ message, type }`) instead of a string. What it does not settle on
    this phone: the installed library is the smoke-test one (`get_recently_played` empty, the one
    album's track a three-second "Test Song"), so "plays a track at the device's rate with N
    underruns" — the acceptance evidence ticket 56 names — still needs the owner's library, and cannot
    be gathered at all until item 80's init exists. Two older consequences stand unchanged: the other
    three ABIs' `.so` files on disk date from **2026-09-23**, before the engine landed, and are
    rebuilt only when a build asks for them; and whether the platform's own `libc++.so` happened to
    export the 22 is moot, since item 78 removed the dependency on it. One small defect went with the
    first attempt: `prebuilt_from_linker` walked three parents up from the compiler, which lands on
    `…/toolchains/llvm` rather than the `…/prebuilt` directory it is looking for, so that fallback
    could never have found the archives — it now walks two, and a failure is loud either way.

82. **The Android context is registered from a crate of its own, before 19f-e, and the entry point has
    to be named in Rust or the linker drops it.** Decided by the owner on 2026-10-16, in two parts:
    item 80's init lands as its own slice rather than as 19f-e's first task (the track is ten days
    long, and it should start from a working device), and the `unsafe` boundary becomes **a separate
    crate** rather than `deny` plus one `#[allow(unsafe_code)]` module — `forbid` is enforceable at
    crate level and erodes the moment it is relaxed anywhere, so the guarantee should hold for every
    file but the boundary, and the compiler should be the thing enforcing it. That is
    `src-tauri/android-context/` (`resonance-android-context`), a workspace member so the host
    toolchain still formats, lints and tests it. It works out as follows. `MainActivity.onCreate`
    calls `initAndroidContext(applicationContext)` **after** `super.onCreate`, because that is where
    the generated `Rust` object initialises and `System.loadLibrary("resonance_lib")` runs; the
    application context rather than the activity because the registration cannot be undone and must
    not point at something a rotation can destroy. The entry point promotes the `Context` to a
    `GlobalRef` — leaked deliberately, since `ndk_context` stores bare pointers and that reference is
    the only thing keeping the jobject alive — and registers it with the `JavaVM`. Registration is
    idempotent on the Rust side behind an `AtomicBool`, and that is required rather than defensive:
    `initialize_android_context` asserts it is called once (`assert!(previous.is_none())`), Android
    can call `onCreate` again for a recreated activity, and an assertion failing inside a JNI call
    aborts the process instead of unwinding into Java. Failures print (via `RustStdoutStderr`, visible
    in logcat) and return rather than raise, which degrades to exactly item 80's behaviour — the
    engine has no device — instead of taking the app down. One thing had to be measured twice. The
    first build of the slice exported nothing: a crate that exists only for a `#[no_mangle]` symbol
    the JVM calls is a crate no Rust code names, so rustc never codegens it and the linker never sees
    the symbol — that `.so` contained wry's unrelated `run_on_android_context` strings and none of
    this crate's own error text. `src-tauri/src/lib.rs` therefore carries one Android-only line,
    `use resonance_android_context as _;`, which marks the crate reachable without importing a name.
    **Measured after, on the packaged arm64 APK:**
    `T Java_com_darkshadow_resonance_MainActivity_initAndroidContext` in `.dynsym`, this crate's error
    strings present in the binary, and the `.so`'s shape unchanged (`U getauxval@LIBC`,
    `t init_have_lse_atomics`, 0 undefined `_Z*`, 0 exported `_Z*`), so the library that already
    loaded on the phone still loads. `classes8.dex` in the same APK contains `initAndroidContext`
    beside `Lcom/darkshadow/resonance/MainActivity;`, which is the other half of the name the JVM
    resolves. **Not claimed:** that it runs. A name match is not a run, and no phone was attached to check
    it — that was true when this item was written and was disproved the same day; item 83 has the device
    run. Phase order, the evidence each phase owes and what phase 2 still needs are ticket 59.

83. **Item 82 runs on the device — and what phase 2 then found is a fact about the library, not the
    engine.** Reconnected the SM-M526B on 2026-10-16 and drove the command surface through ticket 56's
    instrument (no test build): the APK installs, the app launches after a `force-stop` and stays up with
    an **empty crash buffer**, and `audio_engine_start` returns `{"sampleRate":44100,"channels":2}` where
    it previously returned `System("the audio engine is not running")`. Logcat has no
    `android context was not initialized`, and `APM_AudioPolicyManager` routes the app's own stream to
    `AUDIO_DEVICE_OUT_SPEAKER` — the context is found, oboe gets its `JavaVM` _and_ its `Context`, cpal
    opens a real AAudio device, and the path is live rather than merely initialised. Item 82's "not
    claimed" is claimed, on the device. What phase 2 found next is not ours: every load returns
    `Playback: Unsupported audio format: core (probe): no suitable format reader found`, which is
    symphonia choking on a **Subsonic error envelope**, because the phone's library (synced 2026-08-29)
    points at files the server no longer has — the same server reports
    `getScanStatus {"count":0,"folderCount":0}` and `getRandomSongs: []`, and its library mount is 32 KB
    of Navidrome's own directories. The engine's fetch, the minted credentials and the route are all
    sound: fetching the app's own minted URL from the development box returns the server's verdict, not
    audio. Two consequences. Phase 2's real-track numbers need the owner's music present and re-scanned —
    no code change makes an empty library playable. And the misleading error (a server error and an
    unsupported codec are indistinguishable to the caller) is **ticket 60**, fixable and verifiable
    against a fake source with no device at all.

84. **The fetcher classifies a response before the decoder sees it, because symphonia cannot tell an error document from a codec
    it lacks (ticket 60).** Item 83's phase 2 made this concrete: the server answered `200 application/json` with its own error
    envelope, those bytes went to symphonia, and every load reported
    `Unsupported audio format: core (probe): no suitable format reader found`. The mechanism was measured in the dependency rather
    than guessed — symphonia's probe scans for format markers with `while let Ok(byte)` and falls through to
    `unsupported_error("core (probe): no suitable format reader found")`, so a **failed read** and **unrecognised bytes** produce the
    same error, and a genuinely missing decoder (Opus has none here) produces it too. Two failures with different owners were
    rendered identical, which is the opposite of what item 80's failure semantics were built on. The fix keeps the classification
    where the response is already in hand: `SourceError::Server { status, message }` in the byte layer, a `not_audio` check in
    `subsonic_source.rs` that reads the Subsonic envelope's `error.message` first (three tiny `serde` structs — a classification, not
    a second client) and the media type second, and `RangeFetcher::preflight()` — called by `Pipeline::open` **before**
    `TrackDecoder::open`, implemented by the HTTP fetcher as "run the probe now", cached so it costs no extra request. The stage stays
    the one `EngineError::Source` already had, so the app receives `AppError::Network` and retries a fetch rather than treating the
    track as terminally unplayable. What the classifier deliberately does **not** do: call a missing `Content-Type` "not audio"
    (unknown is not a verdict, and the decoder is a better judge of it), or call an empty body an error on a range response (an empty
    window past the end is legal). Verified with a stub HTTP server, no network and no device, including that the message the engine
    now produces does not contain the word "format".

85. **Phase 2 is measured on the phone, and the number that comes back is about the ring's hand-off, not the buffer's size (ticket 59).**
    The library block item 83 recorded was worked around rather than waited on: a temporary 60 s / 44.1 kHz / stereo FLAC was seeded into the
    server's music folder, which Navidrome's folder watcher indexed in seconds (no restart, no scan command) and which was deleted again at the
    end of the pass, leaving the library as empty as it was found. Through the same instrument as item 83, against the APK carrying item 84's
    fix, and over `adb reverse tcp:4533`. **The engine plays a real track on Android, correctly**: `start` gives `44100 Hz, 2 ch`; a real 60 s
    FLAC loads with its exact duration and `gainDb 0`; the position tracks wall clock across 20 s of playback; a 4 s pause freezes it
    (19.637 twice, four seconds apart) and the resume continues from there rather than restarting; `stop` and `shutdown` behave; the crash
    buffer is empty and there is no `UnsatisfiedLinkError`. **The rate is exact and three independent numbers say so**: `AudioTrack` logs
    1025786 frames delivered, AAudio's own timestamps give 20.151 s + 3.009 s = 23.160 s of playing, and 23.160 × 44100 = 1021356 — the
    difference is exactly 4430, one buffer capacity delivered but never consumed at stop. The same arithmetic is what makes "pause is silent"
    a measurement here instead of an assumption: the 4.05 s pause moved zero frames. **The device's own description of the stream** (logcat +
    `dumpsys media.audio_flinger`) is the default path measured rather than the one ticket 51 hoped for: `perfMode 10`, no
    `AAUDIO_PERFORMANCE_MODE_LOW_LATENCY` and therefore `MMAP not used`, a **4430-frame buffer capacity (100.5 ms)** consumed in
    **1476-frame notification steps (33.5 ms)**, float32, with the output thread at 48000 — the platform resamples our 44.1 kHz stream, not
    us. So AAudio's default period here is ~33.5 ms against the desktop's ~49 ms: the same order, not "usually much smaller", and a shipping
    number can be inherited from neither. **The one number that is not settled is the shortfall**: ~1.45 underruns/s on the phone (29 in 20 s;
    35 in 24.3 s; 23 in a 15 s run sampled every 250 ms, never more than 2 in a window) against **1 in a whole run** on the desktop. With a
    750 ms ring and a 33.5 ms callback the ring holds ~22 callbacks, so the failure is not "a ring that cannot hold a period" — it is the
    producer not keeping the ring full, and the candidates are fetch latency on the engine thread (the transport was USB `adb reverse`, and it
    could not be timed from the device: the WebView's CSP blocks a fetch to the server and the phone has no `curl`), the consumer meeting the
    producer's `Mutex` (item 19c's `try_read` compromise counts a held lock as an underrun), and scheduling. The shape — singles and pairs,
    never a burst — rules out long stalls and does not separate them, so **nothing is attributed and nothing is fixed here**. Nor was
    audibility measured: nobody listened to the phone, so this item claims neither clean nor glitched audio. Ticket 51 owns the
    `Default` vs `Fixed(n)` table (only the `Default` cell exists, above) and the timed pause-to-silence figure. Item 84's device claim is now
    made: loading the id whose file the server has lost returns the server's own words
    (`the server answered HTTP 200 without audio: Internal Server Error: open /music/_smoketest/test_song.flac: no such file or directory`)
    with the engine left `failed`, where before this work the same call reported `Unsupported audio format`.

## Amendment — the load's own generation move (2026-10-17): the move the caller asked for

Written after the e2e fixture was taught the engine's protocol (see the CHANGELOG's _Fixed_ entries for
2026-10-17) and the desktop suite went red on two full-player tests. Items 62 and 67 both describe the
**seam**; the engine reports a track change for a **load** as well, and item 67's sentence about what
the engine reports was incomplete in a way that had a user-visible cost. Measured, not reasoned: the two
failures were the evidence, and the same run through the fixture reproduced the desync on demand.

1. **A `trackchange` is a boundary the engine chose, and an explicit load is not one (corrects item 62,
   completes item 67).** The engine bumps `track_generation` in `Applied::Load`'s `Ok` arm — the same
   `fetch_add`-only counter a gapless seam and the end of a crossfade move — and `reports()` reads
   atomics only, so it cannot tell the caller's own load from a seam; its comment is explicit that it
   does not try ("whether the caller asked for it (a load) or not"). Item 62's rule ("announced once, and
   only forwards") therefore filtered repeats and the reset-to-0 and still announced the caller's own
   load, and item 67's handler — _the advance without the load_: `maybeRecordPlay`, then `qm.next()` —
   reads an announcement as "the engine joined a track by itself". Two costs follow, both measured
   through the fixture on 2026-10-17: `qm.next()` **mutates** `currentIndex` (it is not a peek), so the
   player bar showed the successor's title — "Harbour Glass" — over the track that was actually playing
   (Slow Tide), with the loaded track's own duration beside it; and when nothing follows the loaded
   track, item 67's own refusal branch takes it, so playback **paused the moment it started**. The
   controller is the layer that knows the caller asked, so it now records the generation its load is
   about to make and `setGeneration` consumes that expectation and stays silent for that one move — so
   `trackchange` keeps the meaning every consumer reads into it. A refused load never reaches the bump
   (the `fetch_add` is in the `Ok` arm), so its expectation is dropped with the failure instead of
   sitting there to swallow the next real seam. Both halves are pinned in
   `src/lib/stores/__tests__/rust_audio_controller.test.ts`, and the two e2e tests that caught it are
   green. The expectation is a **prediction** (`_generation + 1`) armed _before_ the command, because
   the reporter can carry the move inside the same 200 ms interval the load answers in — a value read
   back afterwards would lose that race and announce the very move this exists to withhold. One window
   can therefore be wrong, and it is recorded rather than left to be found: a seam that completed
   inside that same interval has the same value, so its move is withheld and the load's announced,
   which costs one early queue step in a moment when the player is loading anyway. The alternative is
   the failure above on **every** load.

## Amendment — ticket 47, part 1 (2026-10-19): MP4/AAC priming is trimmed

Items 3 and 8 recorded the same defect from two sides — AAC in MP4 carries its encoder delay in the
container, not the bitstream, so nothing trimmed it. That half of ticket 47 has landed, and it lands
where the defect did: `decode.rs`, not a new module.

1. **The container is the metadata, and this reader is the one that finds it (fixes item 3).** MP4
   declares the encoder's delay and the presented length in one of two places, and `TrackDecoder::open`
   now reads both, preferring the edit list. **The edit list** (`moov/trak/edts/elst`, what ffmpeg and
   every ISO-BMFF muxer this repo can produce writes) gives `media_time` — the media samples to drop from
   the head — and `segment_duration` (in the movie timescale) — the length the listener hears. **The
   `iTunSMPB` freeform tag** (`moov/udta/meta/ilst/----`, what iTunes writes) gives the delay, the
   padding and the original sample count directly, in hex. symphonia reads neither, so the reader walks
   the top-level boxes to `moov`, then either `trak` → `mdia` (sound track only) → `mdhd`/`edts`, or
   `udta` → `meta` → `ilst` → the freeform atom, and converts the numbers to frames once the decoder has
   reported the sample rate. On the committed edit-list fixture that is `media_time = 1024` and a
   presented length of 11025, so `tone.m4a` decodes to the source's **11025 frames** with the tone at the
   head, instead of 12288 with ~23 ms of priming in front of it. The container's own 12049-frame count is
   no longer what the engine reports.

2. **Trimming is a head discard and a tail clamp, and the seek path follows (fixes item 8).** `open`
   discards `head_frames` through a new `discard_frames`, which consumes decoded frames **without**
   advancing `position_frames` — the priming was never part of the track, so the public position still
   starts at zero. `decode_into` stops at `presented_frames`, which is also what `total_frames` and
   `duration_seconds` now return. A seek asks the container in _media_ frames (adding the head back) and
   subtracts it from where the container landed, so track-frame positions are unchanged: "seek past the
   end" now lands exactly at 11025 with nothing left to play rather than 239 frames short.

3. **A container without priming metadata is untouched, and the reader cannot fail an open.** Every step
   of the parse returns `Option` and falls back to the previous behaviour on anything unexpected — not an
   MP4, no `moov`, no edit list and no tag, a video/cover track, an empty edit (`media_time == -1`), or
   numbers that do not describe a trimmable track. It reads at most 16 MB of `moov` and rewinds the
   source before the probe sees it. Three fixtures pin the three outcomes: `tone.m4a` (edit list, trimmed
   to 11025), `tone-itunsmpb.m4a` (no edit list, `iTunSMPB` tag, trimmed to 11025) and
   `tone-noeditlist.m4a` (neither, left at the encoder's 12288) — all three derived deterministically by
   `scripts/audio-fixtures.sh` and asserted both on disk and over the HTTP byte layer in
   `subsonic_source.rs`. The two tests items 3 and 8 named were rewritten to assert the fix
   (`aac_in_mp4_is_trimmed_to_the_source_length`, `seeking_past_the_end_of_aac_lands_on_the_tracks_real_end`).
   **Both decoders agree, independently:** ffmpeg's own edit-list-applied output matches this reader to
   the sample, and ffmpeg's demuxer also honours the `iTunSMPB` fixture (12288 → 11264 on the head trim),
   so the tag's box layout is verified against a third-party reader rather than only against this one.

4. **The seek warm-up is the rest of ticket 47** — a property of the decoder's overlap-add after a jump,
   not of the priming — **and landed as part 2; see the amendment below.**

5. **What the fixture measured that the tone alone would not.** The AAC decode overshoots the source in
   its onset region — peak ~0.76 against the tone's 0.50 — and ffmpeg reproduces it exactly, so it is the
   encoding rather than this decoder. The trim test therefore pins length, onset and pitch rather than
   level: asserting the exact amplitude would have pinned the codec's ringing as if it were the source's.

## Amendment — ticket 47, part 2 (2026-10-19): an AAC seek no longer plays its warm-up frame

The second half of ticket 47. A seek into AAC used to play one ringing frame: AAC reconstructs each frame
from overlapping MDCT windows, so the first packet decoded after a jump has no predecessor to overlap-add
with and its **whole** output rings. Measured on the fixtures, the ringing _overshoots_ the source — peak
0.87 against the tone's 0.50 — which is exactly the click a seek can cause. A packet decoded _after_ that
one is exact. Still `decode.rs`.

1. **The fix is where the container lands, not a filter.** The container's accurate seek lands on the
   packet _containing_ the requested frame, so the ringing packet always straddles it and its tail would be
   played. `seek_to_seconds` now asks the container for a position one codec frame **earlier** (a
   `seek_pre_roll_frames` of two AAC-LC frames — which is also one SBR frame — set at open from the track's
   codec, `CODEC_TYPE_AAC`). The ringing packet then falls inside the gap the accurate seek already decodes
   and discards, and the first _played_ sample is the source's. The cost is one extra packet decoded per
   seek, on AAC only.

2. **The gap is now a media-frame distance, which also fixes a seek to zero.** The discard moved to the
   existing `discard_frames` (now returning what it actually consumed) counted in _media_ frames, rather
   than going through `decode_into`, which stops at the presented end — the pre-rolled seek has to read past
   it to reach the target. This is also why a seek to 0 now decodes and discards the priming packet instead
   of playing inside it. The returned position is still the requested track frame; when a truncated stream
   ends early it reports where it actually stopped, not the request.

3. **The limit became a guarantee, and the test says so.** `an_aac_seek_carries_one_warm_up_frame` — which
   pinned the overshoot — is replaced by `an_aac_seek_lands_on_the_source_not_on_a_ringing_frame`, which
   asserts both that the seek no longer overshoots the tone _and_ that the tail is **bit-exact** against a
   linear decode from the requested frame (not merely from one frame in, as before). Reverting the pre-roll
   to zero fails it (peak 0.87), so the test detects the defect rather than describing it.
