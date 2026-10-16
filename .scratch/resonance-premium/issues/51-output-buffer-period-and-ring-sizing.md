# 51 — The output device asks for 49 ms buffers, and nothing bounds the ring against that

Type: task
Status: ready-for-agent
Priority: P2
Owner: engineering-performance-benchmarker
Blocked by: -

## Problem

Two facts, both measured on the development machine in slice 19d's ignored device
probe (`cargo test --lib audio::output -- --ignored --nocapture`) and now recorded
in ADR-0005's 19d amendment:

```
device: 44100 Hz, 2 ch
callback ran 9 times, asking for 38926 samples → 2162 frames/buffer ≈ 49.0 ms
```

1. **The default period is ~49 ms.** `StreamConfig { buffer_size: BufferSize::Default }`
   means the device (PipeWire behind ALSA `default`) picks, and it picks a period
   roughly five times longer than the latency a transport control wants. A pause,
   a seek or a track change is therefore *at best* one period — ~49 ms — from
   being audible. Repeat on a Play Store phone before believing the number there;
   AAudio's default is usually much smaller, which is exactly why it must be
   measured on that device rather than inherited from this one.

2. **Nothing enforces that the ring can hold a period.** `RingBuffer::new(capacity)`
   takes whatever the caller passes and the engine (19f) has to size it in frames
   of *device* audio. If the ring is smaller than one period, the very first
   callbacks underrun and the track starts with silence — a bug that looks like a
   slow network and is actually arithmetic. Nothing in `output.rs` or `source.rs`
   checks the relationship today, and `render()`'s underrun count is reported but
   not asserted against anything.

## Files to change

`src-tauri/src/audio/output.rs` (buffer-size policy, underrun accounting),
`src-tauri/src/audio/source.rs` (a capacity that can be derived from a device
config rather than passed as a bare number), and the controller that wires them
(19f).

## Implementation approach

1. Measure the period first, on both platforms: extend the ignored probe to try
   `BufferSize::Default` against one or two explicit `BufferSize::Fixed(n)` values
   and report the measured period, underrun count and callback rate for each. A
   smaller period is a dropout risk, not a free win, so the number that ships has
   to come from a measurement on the target — desktop *and* a phone.
2. Then make the relationship explicit: one function that maps a `DeviceConfig`
   (plus a desired latency) to a ring capacity and a `BufferSize`, with the
   margin between them stated. A ring that cannot hold two periods should be a
   test failure, not a runtime surprise.
3. Report underruns as a real counter surfaced to the engine, so a starving
   device is diagnosable from the app rather than inferred from a click.

Do **not** hard-code a period from this machine into the shipping path: the
measured number here is evidence that the default is too long, not a
cross-platform constant.

## Evidence required

1. Measured buffer period on desktop **and** on the Android device, for the
   default and for the chosen fixed size, with the dropout/underrun count for
   each — the table, not the conclusion.
2. A test that a ring sized by the mapping above survives a period, and that one
   deliberately sized too small reports underruns (so the guard is shown to
   detect the failure it exists for).
3. The measured transport latency after the change (pause-to-silence), before and
   after, stated in milliseconds.
