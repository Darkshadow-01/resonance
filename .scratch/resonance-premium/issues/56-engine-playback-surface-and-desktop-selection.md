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
the owner's machine is marked env-not-verified rather than claimed. The Android
package the 19f-e track depends on is checked on the built artifact (see the
packaging status below).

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

### Status at Android packaging (2026-10-16)

Chosen by the owner before starting 19f-e (ticket 54/58 were the alternatives),
because ADR-0006's ~10-day track rests on the assumption that the arm64 package
builds and that the library it ships can be loaded — an assumption nothing had
measured. It was **not** true, and repairing it took **two** attempts: the first
measured clean on every artifact and crashed the app on the owner's phone. Both
the load and the run are now measured on the device, and the same session found
that the engine still cannot open a device on Android — which is now the first
task of 19f-e below.

- **Before the fix (measured on the linked artifact).** The freshly linked
  `src-tauri/target/aarch64-linux-android/debug/libresonance_lib.so` (260,990,296
  bytes) had **22 undefined C++ ABI symbols** in `.dynsym` — `_Znwm`, `_ZdlPv`,
  `_Znam`, `_ZdaPv`, `_ZdlPvSt11align_val_t`, `_ZnwmSt11align_val_t`,
  `__cxa_throw`, `_ZSt9terminatev`, `_ZTVSt11logic_error`/`_ZTVSt12length_error`/
  `_ZTVSt12out_of_range`/`_ZTVSt13runtime_error` and their `_ZTI*`, and the three
  `_ZTVN10__cxxabiv1…class_type_info` vtables — with `NEEDED` naming only
  `libandroid`, `liblog`, `libOpenSLES`, `libdl`, `libm`, `libc` and **no
  `libc++_shared.so`**, under `BIND_NOW` + `-z now`. Slice 19d's ADR item 10
  claimed the opposite because it grepped for **`std::__ndk1`**, a namespace
  prefix none of these 22 carry.
- **Cause.** `oboe-sys` compiles oboe from source through `cc` and calls
  `cpp_link_stdlib("c++_static")` → `-lc++_static` only (its own `shared-stdcxx`
  branch is commented out upstream). All 22 symbols are defined in the NDK's
  **`libc++abi.a`** and **none** in `libc++_static.a`. Reproduced in a scratch
  `cdylib` whose only dependency is `cpal 0.15.3`, so it is the oboe link, not
  this crate.
- **First fix (superseded — it crashed on the phone).** `src-tauri/build.rs`,
  Android-only: link `static=c++_static` then `static=c++abi`, plus
  `cargo:rustc-link-search` for the NDK's per-triple sysroot lib dir (a
  `staticlib` is bundled by rustc's archive step, which only searches `-L`;
  without it the build fails with "could not find native static library
  `c++abi`"). The dir comes from `NDK_HOME` — which the Tauri Android build
  already requires — with `ANDROID_NDK_HOME`/`ANDROID_NDK_ROOT` and the target's
  configured linker as fallbacks. **Measured after: 22 → 1** (the survivor
  `w _ZN5scudo20computeHardwareCRC32Ejm`, weak), 0 exported `_Z*`, and the same
  numbers re-measured on the `.so` extracted from the APK. It read as fixed.
- **Why that `-L` was fatal.** Installed on the owner's SM-M526B (`RFCR90X7R5Z`,
  arm64-v8a, Android 13) and launched, the app died at startup —
  `Fatal signal 11 (SIGSEGV), code 1 (SEGV_MAPERR), fault addr 0x0`, frames
  `getauxval+28` ← `init_have_lse_atomics+12`, both inside
  `libresonance_lib.so` mapped out of `base.apk`, with **no** `cannot locate
  symbol` and **no** `dlopen failed`. Every symbol resolved and the fault was in
  a **statically linked copy of bionic**. The NDK keeps the *static* archives
  (`libc.a`, `libm.a`, `libdl.a`, the libc++ ones) in
  `sysroot/usr/lib/<triple>/` and the *stub* shared libraries (`libc.so`,
  `libm.so`, `libdl.so`) in the per-API subdirectories beside it
  (`…/<triple>/33/`, `…/<triple>/35/`, …), so a root-level `-L` ahead of clang's
  search path made `-lc` resolve to `libc.a`. The artifact shows it: the pre-fix
  `.so` had `U getauxval`, the crashing one **defined** it (`T`, `0x1fd16e0`)
  with **0 `IRELATIVE` relocations**, and `libc.a`'s `getauxval.o` reads bionic's
  `__libc_auxv` — a pointer only the real linker fills in, dereferenced to null
  the first time an ifunc resolver asked a hardware question.
- **The fix that ships.** Pass the two archives as raw **cdylib link args**
  (`cargo:rustc-link-arg-cdylib=` with absolute paths) and add **no `-L` at
  all**: an `-l` library is what obliged rustc to bundle the archive into the
  `staticlib` too (hence the `-L`, which then went to the cdylib link as well),
  while a link arg affects only the link this crate performs. A silent miss would
  ship the same 22 symbols, so the build now **stops** with a message naming
  `NDK_HOME`. **Measured after: 0 undefined `_Z*`** (the weak scudo helper also
  disappears once `libc.a` is out of the link), `U getauxval` restored, 0
  exported `_Z*`, `NEEDED` unchanged, `.so` 261,981,136 bytes against 264,153,808
  for the crashing build. `npx tauri android build --debug --apk --target
  aarch64 --split-per-abi` exits 0.
- **Verified on the device.** The fresh arm64 APK (534,242,103 bytes) installs
  with `adb install -r`, launches and **stays up** — process alive, crash buffer
  empty, no `UnsatisfiedLinkError` — rendering its signed-in UI. The libraries
  are packaged uncompressed and mapped out of the APK under `BIND_NOW`, so a
  running process *is* the proof that every dynamic symbol resolved and no ifunc
  resolver faulted at `dlopen`. `adb logcat` for `cannot locate symbol` is
  empty.
- **Not verified — the engine's device payload, and a real track.** "Plays a
  track at the device's rate with N underruns" (the acceptance line above) still
  has no numbers: the phone's library is the smoke-test one — `get_recently_played`
  returns `[]` and the one album's only track is a three-second "Test Song" — and
  it cannot be gathered at all until the initialisation below exists. It also
  needs the owner's library/login (secure storage is session-only, ticket 49).
- **Found in the same session, and it blocks the engine on Android.** The engine
  commands are registered unconditionally, so they exist in the shipped `.so`;
  driving `audio_engine_start` from the running app returns
  `System("the audio engine is not running")` because `Engine::start`'s thread
  dies in `CpalOutput::open()` with

  ```text
  resonance panicked at ndk-context-0.1.1/src/lib.rs:72:30: android context was not initialized
  ```

  cpal's oboe backend calls `ndk_context::android_context()` for the `JavaVM`
  (`cpal-0.15.3/src/host/oboe/android_media.rs:18`) and oboe's Java interface
  calls it again for the `Context`, which it passes to `getSystemService`,
  `getProperty`, `getPackageManager` and `getDevices`
  (`oboe-0.6.1/src/java_interface/utils.rs`) — **both** pointers are required.
  Nothing initialises them: `initialize_android_context` is called by no crate in
  the tree, and Tauri's Rust side does no JNI of its own (its Android glue is
  generated Kotlin calling wry's `Java_…_Rust_*` externs). **This became its own
  slice rather than 19f-e's first task (ticket 59, decided 2026-10-16):**
  `MainActivity.onCreate` (a tracked, hand-owned file —
  `src-tauri/gen/android/app/src/main/java/com/darkshadow/resonance/MainActivity.kt`)
  now calls a native function that promotes the application `Context` to a
  `GlobalRef` and calls `ndk_context::initialize_android_context(vm, ctx)`. The
  call is `unsafe`, and this crate sets `unsafe_code = "forbid"`, which an inner
  `allow` cannot override — so it lives in `src-tauri/android-context/`, a workspace
  member of its own, and the app crate names it with one Android-only line so the
  entry point is not dropped by the linker. **Verified on the device 2026-10-16:**
  `audio_engine_start` returns `{"sampleRate":44100,"channels":2}`; ticket 59 holds
  the evidence and the phases. The panic is also the engine's
  failure semantics working on a real device: it killed only the engine thread and
  reached the caller as an error, which is exactly what 19f-d-3b's fallback to the
  `<audio>` element is built on.
- **How to drive the engine on the device (reusable instrument).** The app is a
  debug build, so its WebView publishes `@webview_devtools_remote_<pid>` on the
  device: `adb forward tcp:9222 localabstract:webview_devtools_remote_<pid>`,
  then Playwright's `chromium.connectOverCDP("http://127.0.0.1:9222")` and
  `page.evaluate` calling `window.__TAURI_INTERNALS__.invoke(name, args)`. That
  drives the **real command surface inside the running app** — no UI automation,
  no test build, no app changes, and any command, not just the engine's. Two
  details: argument keys are camelCase (`{ url, replayGain }`), and a rejected
  command arrives as an object (`{ message, type }`) rather than a string. A
  usable track id comes from `get_all_albums` → `get_tracks_by_album`, and the
  engine URL is `stream://localhost/<id>` (the credential is added in Rust).
- **Also recorded.** The armv7/i686/x86_64 `.so` files on disk are dated
  **2026-09-23**, before the engine landed, and are rebuilt only when a build
  asks for them — the arm64 APK is the only one built since.
- **Environment recipe.** `export JAVA_HOME=~/.sdkman/candidates/java/current
  ANDROID_HOME=~/Android/Sdk NDK_HOME=~/Android/Sdk/ndk/27.0.12077973` and put
  `$JAVA_HOME/bin` on `PATH` (there is no `java` on the default `PATH` and no
  system `gradle`); then `npx tauri android build --debug --apk --target aarch64
  --split-per-abi`. Run `./gradlew --stop` from `src-tauri/gen/android` afterwards
  to release the ~2 GB the daemons hold.
