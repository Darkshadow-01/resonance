# Deliverable 04 — Audio & streaming engineering report

> Synthesis of the audio/transport layer across all five products. Sources:
> Resonance baseline (01), teardowns 02a–02d (cloned source, tags OBSERVED /
> INFERRED / UNKNOWN). No app was run by us; no latency, CPU, or audio-quality
> was measured by us. Competitor benchmark numbers (e.g. Nori's site figures)
> are reported as _claims with published methodology_, not as our measurements.

## 1. Pipeline comparison

|                | Resonance                                   | Sonora                                            | Naviamp                            | Nocturne                              | Nori                                                          |
| -------------- | ------------------------------------------- | ------------------------------------------------- | ---------------------------------- | ------------------------------------- | ------------------------------------------------------------- |
| Decode         | symphonia 0.5.5 (no Opus — ADR-0005) (01)   | symphonia 0.5.5 broad features (02a §4)           | **BASS** + addons, closed (02b §4) | GStreamer `playbin3` (02c §5)         | vendored symphonia forks + `vendor/opus-rs` (02d §2)          |
| Output         | cpal (desktop), native plugin (mobile) (01) | rodio fork + cpal (02a §4)                        | BASS output (02b §4)               | GStreamer sink (02c §5)               | `output-cpal` + **DSP offload** path (02d §4)                 |
| UI/audio split | webview ↔ Rust via IPC commands (01)        | in-process GPUI entities (02a §2)                 | in-process Kotlin (02b §2)         | in-process GObject (02c §1)           | **core ↔ engine on own thread**, no I/O in player (02d §2)    |
| Buffering      | 512 KB MRU block cache (01, CHANGELOG 19c)  | HTTP range streaming (`sound/src/ranged`, 02a §4) | BASS stream buffering (02b §4)     | 5 s / 10 MB GStreamer buffer (02c §5) | whole-song disk cache + ring (`ahead.rs`, `store.rs`, 02d §4) |

**Read:** every pipeline is credible. The structural difference is Nori's
"I/O-free player core + simulated-output tests" (02d §2) — the only design in
the set that makes the engine testable end-to-end without hardware, and the
closest analogue to what ADR-0011 is already doing with `core`.

## 2. Streaming negotiation (the `format=raw` question)

| Product   | Original-quality path                                                                                                                 | Cap/transcode path                                                                         | Quality granularity                                                                   |
| --------- | ------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------- |
| Resonance | `format=raw` default (01, `subsonic_client`)                                                                                          | `maxBitRate=N&format=mp3` or server-fallback (01)                                          | one global bitrate cap (`prefs.ts:206`)                                               |
| Sonora    | `Transcode::default()` = **leave both codec+bitrate to server** (`music/src/lib.rs:609-646`)                                          | ladder 320/256/192/160/128/96/64 + codec ∈ {mp3,opus,aac} (`lib.rs:634`)                   | user picks codec+ceiling (02a §3)                                                     |
| Naviamp   | `StreamQuality.Original → format=raw` for playback; **original downloads use `/rest/download`** (`NavidromeProvider.kt:1659`, 02b §3) | `stream` with cap for transcoded downloads                                                 | quality enum (02b §3)                                                                 |
| Nocturne  | `maxBitRate` omitted entirely on "Original File" — codec choice fully server-side (02c §4.5)                                          | optional `maxBitRate` only                                                                 | binary: original / server-transcode (02c §4.5)                                        |
| Nori      | download-first resolve, else stream at **per-network quality** (`core/src/stream.rs:11-30`)                                           | `maxBitRate`+`format=opus` forced on metered/second-address (`stream.rs`, `server.rs:164`) | **wifi / mobile / download triples** + stream cache keys `id:bitrate+format` (02d §3) |

**Findings:**

1. **Resonance's three-way scheme is mid-pack.** Sonora lets the user pick
   codec _and_ ceiling; Nori makes quality **network-aware**. Our single global
   cap (OBSERVED `prefs.ts:206`) is the narrowest control surface.
2. **Download-vs-stream endpoint discipline matters.** Naviamp documented the
   rule they found: original bytes must come from `/rest/download`, playback
   from `stream` (02b §3, audit finding 2). Resonance already uses `download`
   for offline files — parity, but we never wrote the rule down.
3. **Naviamp's binary-error hardening** (inspect a bounded prefix of an HTTP
   200 so an API error can't be stored as audio — 02b §3, finding 4) is a class
   of bug Resonance's outbox/download path should explicitly guard. Status in
   Resonance: **UNKNOWN** (not audited this pass).
4. **Nocturne's silent `{}` failure mode** on unsupported endpoints (02c §4.1)
   is the anti-pattern: capability detection must be explicit (Naviamp's
   audit-driven gating is the model; Resonance's evidence-matrix is adjacent).

## 3. Gapless, crossfade, transitions

|           | Mechanism                                                                                                                                                                            | Evidence                                              |
| --------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------- |
| Resonance | sample-exact gapless (MP3/FLAC/WAV; AAC priming patched d2419bd); equal-power crossfade 1–12 s with a gapless rule table (never between album tracks/skips/streams)                  | OBSERVED `dsp.rs:39-43,511+` (01)                     |
| Sonora    | gapless join with container-aware trimming (`trim.rs`, `sink.rs:127`)                                                                                                                | OBSERVED (02a §4)                                     |
| Naviamp   | BASS gapless + crossfade; **beat-tracked DJ transitions requested** (#683/#682)                                                                                                      | OBSERVED (02b §4)                                     |
| Nocturne  | playbin `about-to-finish` preload — mechanism real, not aurally verified; **no crossfade**                                                                                           | OBSERVED/INFERRED (02c §5)                            |
| Nori      | per-format gapless joins with encoder delay/padding told per song; **AutoMix**: onset/tempo/beat/structure analysis at 86 frames/s, time-stretch + pitch-shift, fuzzed planner tests | OBSERVED `offload.rs`, `player/src/automix/` (02d §4) |

**Read:** Resonance's crossfade rule table (01) is _more conservative and
better specified_ than Nocturne's and equal to Sonora's. The frontier is Nori's
AutoMix — real DSP beat-matching, not a fade. That is P2+ territory for us, but
the **planning/analysis split** (analysis in DB, planner asked by engine,
simulated-output tests) is the pattern to copy if we ever go there.

## 4. EQ, loudness, per-output behaviour

|           | EQ                                                                                                        | ReplayGain/loudness                                       | Per-output profiles                                     |
| --------- | --------------------------------------------------------------------------------------------------------- | --------------------------------------------------------- | ------------------------------------------------------- |
| Resonance | **10-band engine + IPC, zero UI** (W1)                                                                    | shipped, track/album + clip prevention (`dsp.rs:318-493`) | ❌ absent (W5)                                          |
| Sonora    | presets, named profiles, 50-step undo, glided edits, clip warning — **and device rules keyed per output** | Gain/Limited handling                                     | ✅ **strongest of the five** (`state/src/equalizer.rs`) |
| Naviamp   | mixer settings + sleep-timer fade; #629 loudness target/peak protection requested                         | ✅                                                        | 🟡 playback profiles (album/playlist/global) (02b §4)   |
| Nocturne  | 6-band, −12…+12 dB, presets, GSettings-bound                                                              | rgvolume+rglimiter, track/album, **no pre-amp** (#276)    | ❌                                                      |
| Nori      | AutoEQ (~6k headphone curves — data **UNKNOWN**) + **per-output sound profiles**                          | applied as volume, never re-encoded                       | ✅ (02d §4)                                             |

**Read:** Sonora and Nori both treat "the output changed" as an EQ event.
Resonance ships the DSP but hides it (W1) — surfacing our existing 10-band EQ
with presets is the cheapest A2 win in the roadmap, and per-output profiles are
the natural second step (both precedents are read).

## 5. Prefetch, caching, download scheduling

- **Nori burst prefetch** (`engine/src/ahead.rs`, OBSERVED): upcoming songs
  fetched _whole to disk_ on a short-lived thread "while the network is awake
  anyway", take-over semantics so no byte is fetched twice, then the engine
  sleeps. Site claims (quiet-interval CPU, thread switches) are **their
  measurements**; the mechanism explaining them is ours to read.
- **Sonora adaptive downloads**: 2 concurrent, exponential rest, ease-in
  (`state/src/downloads.rs:1-30`) vs Resonance's fixed concurrency (01).
- **Naviamp storage budget**: warn/fill-before-overfill requests (#703) —
  download UX Resonance doesn't have.
- **Resonance**: 512 KB MRU block cache, no HTTP-level cache, every cover miss
  is a server request (01). Prefetch of upcoming tracks: **not evidenced** in
  the baseline (UNKNOWN — likely absent; verify before claiming a gap).

## 6. Failure behaviour (the quiet differentiator)

|           | On playback error                                                                 |
| --------- | --------------------------------------------------------------------------------- |
| Resonance | **not audited this pass** — UNKNOWN; worth an explicit test                       |
| Naviamp   | persisted, timestamped listen fallback + bounded binary-error inspection (02b §3) |
| Nocturne  | ❌ **bus errors only logged** (`player.py:344`) — matches open #310 (02c §5)      |
| Nori      | ✅ DSP stall watchdog reading both frame counts; HTTP retries elsewhere (02d §4)  |
| Sonora    | ❓ not evidenced                                                                  |

**Read:** Nocturne proves that HTTP retries do not save a stalled pipeline.
Whoever ships error recovery first among this set gets a real reliability story;
Nori is currently ahead.

## 7. Audio verdict & what to adopt

**Resonance's engine is not the problem — its surface and its network policy
are.** The engine already beats Nocturne on paper (EQ bands, crossfade,
ReplayGain, error surface UNKNOWN vs logged-and-forgotten) and matches Sonora
on gapless discipline.

Adopt (ordered, detail in Deliverable 09):

1. **EQ UI + presets** on the engine we already have (kills W1; Sonora/Nori
   prove the interaction pattern).
2. **Network-aware quality triples** (wifi/metered/download) — Nori's model on
   top of our existing three-way negotiation.
3. **Whole-song prefetch of upcoming queue items** to cut per-track latency
   (Nori's `ahead.rs` semantics, scaled down).
4. **Downloaded-bytes-first resolve seam** if not already unified (Nori's
   `resolve_now()`; ours may already be equivalent — verify).
5. **Explicit playback error recovery** (skip/reconnect policy) — do not be
   Nocturne.
6. **Adaptive download pacing** (Sonora) once concurrency becomes a complaint.

Avoid:

- BASS (closed dependency; Naviamp needed a GPL linking exception).
- Nocturne's silent `{}` capability failures and log-only bus errors.
- Shipping AutoMix-class DSP before the EQ UI exists — polish the floor before
  the ceiling.
