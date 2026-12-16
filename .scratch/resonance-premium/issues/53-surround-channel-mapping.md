# 53 — Nothing maps surround channels: 5.1 → stereo, and stereo → a 6-channel device

Type: task
Status: implemented-phase-1
Priority: P3
Owner: engineering-senior-developer
Blocked by: -

## Problem

Slice 19f-a's `ChannelMixer` (`src-tauri/src/audio/mix.rs`) supports exactly four
pairs — 1→1, 1→2, 2→1, 2→2 — and returns
`MixError::Unsupported { from, to }` for everything else. That is deliberate and
better than the alternative (truncating 5.1 to its first two channels is wrong
audio delivered confidently), but it is a hard stop on two real cases:

1. **A 5.1 file in the library.** FLAC/WAV/Opus all carry multichannel, and a
   `TrackDecoder::channels()` of 6 meets a stereo device with no mapping.
2. **A multichannel default output device.** cpal reports whatever the OS default
   is; on a machine whose default sink is an HDMI/AV receiver that is often 6
   channels, and then *every* stereo track is unmappable.

Neither is common, and the second is rarer than the first — but both are silent
failures in the sense that matters: the user presses play and nothing happens.

## Why this cannot reuse 1↔2's reasoning

19f-a's rules are level rules ("do not invent level"), and both of them are
layout-free because mono and stereo have only one plausible arrangement. Six
channels do not. A downmix has to know **which** input channel is the centre, and
whether the LFE belongs in a music mix at all; an upmix has to decide whether the
centre and surrounds get signal, silence, or a derived copy. And the layout is not
implied by the count: `symphonia` exposes a `Channels` bitflag, and FLAC's channel
order is not WAV's for the same layout. Guessing from the count would be the exact
"hidden decision" ADR-0005 19f-a refused to make.

## Implementation approach

1. **Take the layout, not the count.** Extend the seam so a caller passes what the
   decoder actually reported (`symphonia`'s `Channels`) alongside the device's
   channel count, and only map layouts that are *named* — 5.1 (FL, FR, FC, LFE,
   BL, BR) and 5.1 → stereo at minimum.
2. **Use a published matrix rather than inventing one.** ITU-R BS.775's stereo
   downmix is the standard: centre and surrounds at −3 dB (0.7071) into the
   respective side, **LFE discarded**, with a comment saying why (it is an
   effects channel whose content is usually already in the mains, and folding it
   in is how a downmix clips). State the matrix in the module doc as coefficients,
   not as prose.
3. **Decide the upmix direction separately and state it.** A stereo track on a
   6-channel device has no standard answer. The defensible, boring one is front
   L/R carry the signal at unity and the remaining four are silent — no invented
   centre, no phantom surrounds — because anything else is a synthesis choice, not
   a mapping. Whatever ships, it has to be written down next to the coefficients.
4. **Keep the refusal path.** An unnamed layout still returns
   `MixError::Unsupported`; the engine (19f) can then ask the server for a stereo
   transcode, which for a 5.1 file is the better answer anyway — the server owns
   the file and can do the job with the layout it knows.

## Evidence required

1. **An impulse-per-channel test**, not a level test: put a single 1.0 sample in
   input channel *n* and assert exactly which output channels receive it and at
   what gain — that is the only assertion that catches a swapped centre and LFE.
2. Per-case measured gains in dB, stated against BS.775's published values
   (front at 1.0 = 0.00 dB, centre/surround at 0.7071 = −3.01 dB, LFE at 0).
3. The 5.1 → stereo case shown to be inside the existing `stereo → mono` rule's
   documented bounds, so the two downmix rules cannot disagree about level.
4. A fixture: a synthesised 6-channel tone (as `scripts/audio-fixtures.sh`
   synthesises the others — nothing third-party), committed, so the test needs no
   ffmpeg and CI stays deterministic.

## Phase 1 Implementation Summary (2026-12-12)

- Extended `ChannelMixer::with_layout(from_channels, to_channels, layout)` in
  `src-tauri/core/src/audio/mix.rs` with ITU-R BS.775-3 stereo downmix (`FL`/`FR`
  at `1.0`, `FC`/`BL`/`BR`/`SL`/`SR` at `-3 dB` = `0.7071`, `LFE` discarded at
  `0.0`) and unity front-main stereo→multichannel upmix (`SL`/`SR`/`C`/`LFE` silent).
- Unnamed layouts or unsupported height/Atmos-style channel configurations return
  `MixError::Unsupported`, allowing the engine/controller to trigger clean server
  transcode recovery instead of silently truncating channels.
- Exposed `ChannelTransform` through `EngineTrackPayload.channelTransform` into
  `liveTrackFormat`, `formatSignalLine`, and `SignalPathPopover` so the user sees
  downmix transforms honestly in the UI.
- Added unit tests for BS.775-3 impulse routing and channel rejection in `mix.rs`
  plus TypeScript assertions in `audioQuality.test.ts` (note: Rust `cargo test`
  pending Rust toolchain execution).
