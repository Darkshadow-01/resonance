# 57 — The engine has no playback rate, so desktop speed is disabled until it does

Type: task
Status: ready-for-human (it is a real DSP slice, and its size is the owner's call)
Priority: P3
Owner: engineering-senior-developer
Blocked by: 56 (19f-d — the swap that exposes the gap)

## Problem

Playback speed is shipped today on **both** paths: `HtmlAudioController` writes
`<audio>.playbackRate` (desktop) and `NativeAudioController` forwards to the
plugin's `setRate` (mobile, `supportsPlaybackRate = true`), and `FullPlayer` has
a speed chip that cycles `SPEEDS` and persists through `getPlaybackSpeed()`.

The native engine has **no rate control at all**, and the honest version of one is
not a resample: changing rate by resampling changes pitch, so a "1.5×" that sounds
like a chipmunk is not the feature that exists today. The feature that exists
today is **pitch-preserving time-stretch** (WSOLA / SOLA / a phase vocoder — the
browser implements it inside the media element), and that is a real DSP stage with
a real cost, not a parameter on an existing one.

Owner decision (2026-10-16, at the 19f-d boundary): **ship 19f-d and disable the
speed control** rather than block the whole ADR-0005 direction on this. The
`AudioController` contract already anticipates it — "when false, the UI should
disable the speed control rather than silently no-op" — so 19f-d sets
`supportsPlaybackRate = false` and the chip states the limitation. 19f-e inherits
the same gap on Android, and this ticket closes both.

## Scope (when it is picked up)

1. **A time-stretch stage in the chain**, between decode and the device, keeping
   the pitch: overlap-add on the decoded frames at the track's own rate, before
   the channel mapper and the resampler (so the rest of the chain is unchanged and
   the ring sizing stays in device time).
2. **The control plane follows the existing rule** (ADR-0005 item 40): rate is a
   control a listener *drags/cycles* and must move while audio is in flight, so it
   is a consumer-side setting like volume and the EQ — **not** a per-track
   constant in the pipeline. Whether it can sit at the consumer (after the ring)
   at all is the first thing to work out: stretching after the ring means the ring
   drains at a different rate than it fills, which is the thing to measure rather
   than assume.
3. **`Engine::set_playback_rate(rate)`**, `supportsPlaybackRate = true` on the
   controller, and the chip re-enabled — with the same clamp/validity rules the
   HTML controller has (0.25–4, non-finite ignored).
4. **Gapless and crossfade interactions are stated, not discovered**: a rate
   change mid-album meets the seam rule, and a crossfade between two rates is a
   case `plan_transition` should decide explicitly.

## Acceptance criteria

- A 1.5× track plays faster at the **same pitch** — measured as a frequency
  estimate of a known tone, not by ear (the fixtures are 440 Hz; at 1.5× a naive
  resample would read 660 Hz, a correct stretch still reads 440 Hz).
- Rate is heard within one period, like volume and the EQ.
- Gapless and crossfade still pass their existing tests at rate 1.0.
- Android (19f-e) gets the same flag and the same chip behaviour.

## Tests required

- A tone at 0.5×, 1.0×, 1.5×, 2.0×: duration changes by the ratio and the measured
  pitch does not (this is the assertion that separates a stretch from a resample).
- Boundary behaviour: a rate change at a seam; a rate change with the ring full.
- The existing engine suite unchanged at 1.0×.

## CI gate

`cargo test --all`, `npm run check`, `npx vitest run --no-file-parallelism`.

## Evidence required

The pitch measurement at each rate (numbers, with the fixture named); the cost of
the stage (CPU per period, since the ring's jitter budget is the thing a stretch
eats into); test names.
