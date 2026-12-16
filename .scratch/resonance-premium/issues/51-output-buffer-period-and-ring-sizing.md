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

## Progress — 19f-c1 (2026-10-16)

**Two of the three implementation steps are done, and one of them was done by
building the engine.** Step 2 (the mapping) and step 3 (underruns as a real
counter) landed in `audio/engine.rs`:

- `ring_samples(device, target_ms)` is the one function that maps a
  `DeviceConfig` to a capacity. `RING_TARGET_MS = 750` is a **jitter budget, not
  a latency target** — the ring does not have to be small for responsiveness
  because a seek clears it and volume is applied at the consumer — and the
  result is floored at one `CHUNK_FRAMES` (2048) chunk, because a ring smaller
  than the engine's own pass could never take a whole one. At 44.1 kHz stereo
  that is **66150 samples**. Tested.
- `Engine::underruns()` is the counter from step 3, incremented in the producer
  on every short read (a `try_read` that finds the lock held counts too — from a
  callback with a deadline they are the same event). `EngineProducer`'s test
  asserts that an empty ring increments it.
- The ring is built from `ring_samples` at engine start, so no caller passes a
  bare capacity any more.

**Measured on the development machine through the real device** (the engine's
`#[ignore]`d probe, `cargo test --lib audio::engine -- --ignored --nocapture`):

```
device=44100 Hz, 2 ch underruns=1
```

One underrun, and it is the **first** period — the device asked for audio before
the first chunk had crossed the network and been resampled. That is the expected
count for a 750 ms ring, and it is the number this ticket exists to make visible.

**Still owed, and none of it is guessable from here:**

1. **The period table.** `BufferSize::Default` is still what ships (19d's
   decision, untouched). Step 1 — `Default` against one or two
   `BufferSize::Fixed(n)` values, with the measured period, underrun count and
   callback rate for each — has **not** been run, on either platform. The 49 ms
   figure is still one desktop machine's measurement of the default.
2. **The Android half**, which is the half that decides the shipping number:
   AAudio's default period is usually much smaller than PipeWire's, and a phone
   is where a long period costs battery and a short one costs dropouts.
3. **Pause-to-silence latency, before and after.** The engine reports position
   and underruns but nothing yet measures the interval between `pause()` and the
   speaker going quiet.

## Progress — the Android `BufferSize::Default` point (2026-10-16, ticket 59 phase 2)

Step 1's Android half now has its first cell, measured through the engine on the
owner's SM-M526B (Android 13, arm64-v8a) while a real 60 s FLAC played over the
app's own Subsonic path. The device's own logs, not an inference:

```text
AudioStreamBuilder: perfMode = 10, callback: ON with frames = 0
AudioStreamBuilder: build() MMAP not used because AAUDIO_PERFORMANCE_MODE_LOW_LATENCY not requested
OboeAudio: AudioStreamAAudio.open() format=2, sampleRate=44100, capacity = 4430
AudioFlinger: Client defaulted notificationFrames to 1476 for frameCount 4430
AudioFlinger: setMixerOutConfig select, mixer out f 5, s 48000, thread out f 4, s 48000
```

| | Android (SM-M526B, `BufferSize::Default`) | Desktop (development box, 19f-c1) |
| --- | --- | --- |
| period | **1476 frames ≈ 33.5 ms** (AudioFlinger's notification period for the buffer) | 2162 frames ≈ 49.0 ms |
| buffer capacity | **4430 frames ≈ 100.5 ms** | not measured |
| low-latency / MMAP | **not requested** (`perfMode 10`; `MMAP not used`) | n/a |
| device output rate vs the track | 44100 in, **48000** output thread — the platform resamples, not us | 44100 |
| underruns | **~1.45/s steady**: 29 in 20 s, 35 in 24.3 s, 23 in 15 s sampled every 250 ms (max 2 per window) | **1 in a whole run** |

What that supports, and what it does not.

- **The guess in step 1 above is wrong on this device.** AAudio's default period
  here is ~33.5 ms against the desktop's ~49 ms — the *same order*, not "usually
  much smaller" — so a shipping number can be inherited from neither machine.
- **`Default` is not the failure mode step 2 was written against.** A ring that
  cannot hold a period is not what is happening: 750 ms of ring against a 33.5 ms
  callback is ~22 callbacks of cover (7 against the 100.5 ms capacity). A
  shortfall ~1.45 times a second is the **producer not keeping the ring full** —
  a hand-off problem, not a ring-size one. Candidates, deliberately not chosen
  between here: fetch latency on the engine thread (the transport was USB
  `adb reverse`, untimeable from the device — the WebView's CSP blocks a fetch to
  the server and the phone has no `curl`), the consumer meeting the producer's
  `Mutex` (`try_read`'s documented rule counts a held lock as an underrun, 19c),
  or scheduling on the phone. The shape is singles and pairs, never a burst, which
  rules out long stalls and does not separate the rest.
- **Not measured, so not decided:** whether it is audible (nobody listened to the
  phone), and the `Fixed(n)` cells — this table is one row of the matrix step 1
  requires.

One thing it does settle: **pause-to-silence has a hard bound.** The 4.05 s pause
consumed **zero** frames — `AudioTrack` logged `1025786 frames delivered`, and
23.160 s of playing time × 44100 + one 4430-frame buffer = 1025786 exactly — and
`AAudioStream_requestPause` was logged at the same instant as the command. The
transition itself is still not timed in milliseconds, which is what step 1's third
evidence item wants.

## Evidence required


1. Measured buffer period on desktop **and** on the Android device, for the
   default and for the chosen fixed size, with the dropout/underrun count for
   each — the table, not the conclusion.
2. A test that a ring sized by the mapping above survives a period, and that one
   deliberately sized too small reports underruns (so the guard is shown to
   detect the failure it exists for).
3. The measured transport latency after the change (pause-to-silence), before and
   after, stated in milliseconds.
