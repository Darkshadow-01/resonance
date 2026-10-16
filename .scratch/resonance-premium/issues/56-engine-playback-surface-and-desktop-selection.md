# 56 — The engine plays; the app still cannot ask it to (19f-d)

Type: task
Status: ready-for-agent
Priority: P1 (it is the slice that makes 19f-c audible)
Owner: engineering-senior-developer, engineering-frontend-developer, engineering-desktop-app-engineer
Blocked by: -

## Problem

As of `de624c9` the native core is complete and **invisible**. `Engine` owns
decode → channel map → resample → ring → cpal, the transport, volume, the EQ,
ReplayGain, the gapless seam and the crossfade — and it has:

- **no Tauri surface**: `src-tauri/src/lib.rs` registers the native-audio plugin
  and nothing else that touches `audio::engine`, so no command reaches `Engine`;
- **no TypeScript controller**: `src/lib/stores/audio_controller.ts` ships
  `HtmlAudioController` (desktop) and `NativeAudioController` (mobile, through
  `tauri-plugin-native-audio-api`), and nothing constructs an `Engine`;
- **no selection**: there is no place that chooses between them.

So on desktop the app still plays through a WebKitGTK `<audio>` element, which is
exactly what ADR-0005 replaces — codec support is the user's GStreamer install,
the crossfade/gapless/EQ/ReplayGain work of 19a–19f-c2-b-2 runs only under
`cargo test`, and **19f-d is the slice that makes any of it real**. Two tickets
are queued behind it: 54 (the EQ/ReplayGain settings surface) needs a controller to
call, and 55 (report the previous track until its ring lead has drained) needs the
progress path this slice builds.

## The one thing that is not just plumbing

`AudioController` has **no way to say "here is what plays next"**, and the player
store does its own transition work today: `_crossEl` is a **second
`HTMLAudioElement`** that the desktop crossfade plays through
(`player.svelte.ts:257`, `:1028-1120`), while volume ramp and
`cancelCrossfade`/`_crossfadeBlocked` police it. A controller backed by the engine
must **not** run that path: two crossfades would be layered on one another, and
the engine's is the one that is measured. So the interface gains an optional
capability — a controller that performs its own transitions says so, and the
player hands it the next track (`Engine::queue_next`, which already takes the
transition and the fade length) instead of warming a second element and ramping.
`HtmlAudioController` and `NativeAudioController` keep their current behaviour
untouched; only the new controller opts in.

## Scope — three sub-slices, each shippable on its own

### 19f-d-1 — the Rust surface (commands + events)

Wrap the engine's existing verbs — `load`, `play`, `pause`, `seek`,
`set_volume`, `queue_next(transition, crossfade_seconds)`, `clear_next`,
`set_eq_bands` — as Tauri commands, and get state *out*. The engine already
publishes progress in **atomics** (`Engine::status`: position, duration, generation,
underruns, state), which is the fact that decides the mechanism: reading them costs
one atomic load and no lock, so a **reporter thread** polls and emits at a fixed
cadence rather than making the engine thread call into the app.

- `audio://state` (playing/paused/ended/failed), `audio://progress`
  (position + duration + `track_generation`), `audio://ended`,
  `audio://error`, and `audio://track-change` (the generation moved — the seam and
  the fade report through this one signal, per ADR-0005 items 53 and 55).
- `seek` must survive being called while a track is loading, and every command
  needs an answer rather than a silent no-op: the errors the engine already names
  (`NoCurrentTrack`, `NotASeam`, an unopenable device) are returned to the caller.
- The **device-open failure is reported, not swallowed** — it is what makes
  19f-d-3's fallback possible, and the engine was built to return it.

### 19f-d-2 — `RustAudioController`

`RustAudioController implements AudioController`, mapping the interface onto the
commands, and being **honest about the two capabilities the engine does not have**:

- `supportsVolume = true` (the engine applies it at the consumer, so a dragged
  slider is heard immediately — the whole reason for that placement).
- `supportsPlaybackRate = false` — the engine has no rate control. The interface's
  own contract says the UI must then **disable** the speed control rather than
  show a dead one; that is a real user-visible change and needs its own test.
  **Owner decision (2026-10-16): ship the engine and disable the chip**, rather
  than block the whole ADR-0005 direction on a pitch-preserving time-stretch —
  speed is a shipped feature on both paths today, so the honest version of it is a
  DSP stage, and that is **ticket 57**. 19f-e inherits the same flag on Android.
- `setSrc(url)` becomes `audio_load`, which is **fallible and async** while the
  interface's `setSrc` is sync `void` — so the failure must surface through
  `onError`, and the player's existing "must not `play()` over a stale source"
  rule has to hold (see `setAudioSrc`, `player.svelte.ts:589`).
- `onProgress` has no meaning yet: the engine's ring has no byte ranges. Emit an
  **empty** list and record the reason rather than inventing a horizon the player
  would draw as a loaded bar (ticket 51 owns the real answer).
- `currentTime`/`duration`/`paused` come from the last state event, and
  `onTimeUpdate` from the progress event at the reporter's cadence.

### 19f-d-3 — selection, and the fallback that earns its keep

Desktop selects `RustAudioController`; **if the device cannot be opened it falls
back to `HtmlAudioController`** rather than starting an engine that plays silence
(the same failure mode 19f-c1 refuses to hide). Android stays on
`NativeAudioController` until 19f-e. The player's transition path branches on the
new capability: engine controller → `queue_next`; otherwise → the existing
`_crossEl` ramp. Desktop first, so the result can be heard.

**Implemented in two commits**, because the second is the one that can be heard
and the first is worth isolating:

- **19f-d-3a — the player is engine-aware ✅** (invisible: nothing selects the
  controller yet). The capability branches in `player.svelte.ts` (gain, the
  transition hand-off, the track-change advance, `clearNext` on queue edits), the
  disabled speed chip, and tests driven by a controller double that advertises
  the engine's capabilities. Shippable and green while desktop still plays
  through the element.
- **19f-d-3b — the selection and the fallback ✅**: the layout constructs the
  engine controller on desktop, `start()`'s rejection (a device that cannot be
  opened) falls back to `HtmlAudioController` with a toast that says so, and the
  crossing at 768px still swaps controllers. Because `start()` is awaited the
  selection is now **sequenced**: a crossing that supersedes an in-flight attempt
  disposes the controller it prepared instead of binding it, so a device opened
  by a run the viewport has already left is released rather than held.

## Acceptance criteria

- On desktop, a track plays through the engine and the whole 19a–19f-c2 chain
  runs in the app rather than only in tests.
- A crossfade set in preferences happens **once** — the engine's — and the
  webview's `_crossEl` path does not also run.
- Gapless album advance moves `track-generation` and the UI follows the second
  track rather than the first.
- A device that cannot be opened falls back to the HTML controller and says so;
  it does not produce a silent player.
- The speed control is disabled (with the interface's explanation) under the
  engine controller, and enabled under the HTML one.
- Android behaviour is unchanged.

## Tests required

- Rust: commands return the engine's errors verbatim (no-current-track,
  not-a-seam, an unopenable device); a reporter tick emits state/progress/
  generation; no engine-thread → app-handle call.
- TS (vitest): `RustAudioController` maps each interface member onto its command
  and its event; `supportsPlaybackRate === false` disables the speed control;
  `setSrc` failure reaches `onError` and the player does not `play()` over a stale
  source; the player takes the `queue_next` branch when the controller opts in and
  the `_crossEl` branch when it does not (both directions, so neither path rots).
- The existing crossfade/gapless player tests must stay green — this slice adds a
  backend, it does not change what the HTML path does.

## CI gate

`cargo test --all`, `npm run check`, `npx vitest run --no-file-parallelism`.

## Evidence required

The commands and event names; a desktop run of a real track through the engine
(with the underrun count and the device's rate/channels); the fallback path
exercised deliberately (an unopenable device); test names. Anything only heard on
the owner's machine is marked env-not-verified rather than claimed.

### Status at 19f-d-3b (2026-10-16)

- **Covered by committed tests.** The command/event names and each interface
  member's mapping; the reporter's tick, state/progress/generation and the single
  `ended`; the engine's errors returned verbatim; the speed control disabled under
  the engine and enabled under HTML; the player's two branches (hand-over vs
  `_crossEl` — both directions); the fallback **with a controller double whose
  `start()` rejects**, including that the discarded controllers are released and
  that a crossing landing mid-open binds nothing superseded. The Rust side keeps
  two `#[ignore]`d real-device tests —
  `plays_a_fixture_to_the_real_device` and
  `plays_two_tracks_gaplessly_to_the_real_device` (`cargo test -- --ignored`) —
  which play the committed fixture through the sound card and report the device's
  rate/channels and the underrun count. What no test can cover is the **wiring
  between the Rust surface and the app** (the Tauri command bodies against a real
  `AppHandle`): `tauri`'s `test` feature yields `AppHandle<MockRuntime>` while every
  command takes `AppHandle<Wry>`, so that seam is verified by `generate_handler!`
  expanding cleanly plus the pure `reports`/`Snapshot` unit tests, not by an
  end-to-end command test — a limit stated in ADR-0005, not a gap to rediscover.
- **Not yet verified — needs the owner's machine (env-not-verified).** A real
  track playing through the engine *in the app*, because resolution needs a
  signed-in server (`resolvePlayUrl` is empty without one) and the environment has
  no live Navidrome; a crossfade heard once, not twice, at a real boundary; a
  gapless album advance followed by the UI; and the fallback with a genuinely
  unopenable device. These are the acceptance criteria above and none of them is
  claimed yet. Running the app signed in and reading the engine's console line
  (device rate/channels + underrun count) settles the first; the rest follow from
  the same session.
