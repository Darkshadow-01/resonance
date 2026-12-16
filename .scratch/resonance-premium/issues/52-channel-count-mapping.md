# 52 — Nothing maps a track's channel count onto the device's

Type: task
Status: resolved
Priority: P2
Owner: engineering-senior-developer
Blocked by: -

**Resolved in slice 19f-a** (`src-tauri/src/audio/mix.rs`, ADR-0005 amendment
items 21–24). The policy is implemented and measured: mono → stereo duplicates at
unity (measured 0.00 dB), stereo → mono averages (measured 0.00 dB for a
correlated pair — bit-identical to the source — and −6.02 dB for a hard-panned
one), an out-of-phase pair cancelling to silence is pinned as a property of the
material, and anything outside 1↔2 is a stated `MixError::Unsupported { from, to }`
rather than a truncation. The gap between the ticket's wording and what shipped is
step 1's ">2 channels handled by a named downmix matrix": a named matrix needs the
channel *layout* rather than the count, so it moved to **ticket 53** instead of
being guessed at here. Twelve device-free tests; 588 Rust tests total.

## Problem

Slice 19e's `Resampler` deliberately converts **rate only**, and says so: it
preserves the channel count from input to output. Nothing in the engine yet turns
a mono track into a stereo device buffer, a stereo track into a mono one, or a
5.1 file into either. The device is *asked* what it wants (`DeviceConfig { sample_rate,
channels }`, slice 19d) and the decoder reports what the track is (`TrackDecoder::channels`,
slice 19b), so the mismatch is reachable on day one — a mono podcast on any desktop
device, a 5.1 FLAC on a phone — and today it would be handed to `cpal` as a
mismatch.

This is deliberately **not** in `resample.rs`, because it is not arithmetic: a
downmix is lossy (which coefficients? does the LFE go anywhere?) and a duplication
changes perceived level. Those are policy choices that belong to the engine that
knows the track from the device (19f), and inventing them silently inside a
resampler would be the kind of hidden decision this repo writes ADRs about.

## Files to change

`src-tauri/src/audio/resample.rs` (or a new sibling module next to it),
`src-tauri/src/audio/output.rs` (the device's channel count is the target), and
the controller that wires them (19f).

## Implementation approach

1. Decide the policy and write it down before coding it: mono → stereo by
   duplication (not by a 0.5 gain), stereo → mono by averaging (with the −3 dB
   question answered explicitly), and >2 channels handled by a named downmix
   matrix rather than an average of everything. Whatever is not supported should
   be an explicit error, not a silent truncation to the first two channels.
2. Keep it a pure function over `&[f32]` in and out, like `dsp.rs`, so it is
   testable with no device — the same reason 19a went first.
3. Make the relationship visible at build time: a converter built from
   `(track_channels, device_channels)` that reports whether it is a no-op, so the
   common stereo→stereo case costs nothing.

## Evidence required

1. A test per policy case: mono → stereo (both channels equal the source, peak
   unchanged), stereo → mono (the average, at the stated gain), and an unsupported
   count is a stated error rather than a truncation.
2. A measurement of the level change for each conversion, in dB, so the "changes
   perceived level" claim above is a number rather than an assertion.
3. The stereo → stereo path confirmed bit-exact and allocation-free, as
   `Resampler::is_passthrough` does for matching rates.
