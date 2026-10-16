# 59 — The engine cannot open a device on Android, and 19f-e is a `Player` over it

Type: task
Status: in progress — phase 1 verified on the device; phase 2 blocked on the owner's library
Priority: P1 (19f-e's design assumes this works)
Owner: engineering-mobile-app-builder, engineering-senior-developer
Blocked by: -

## Problem

Found on 2026-10-16 while verifying the Android package before starting 19f-e
(ADR-0005 item 80), and found the only way it could be: by running the engine
inside the app on a phone. The packaging was fine — the library loads and the app
runs — but the first call to `audio_engine_start` returned
`System("the audio engine is not running")`, because the engine thread died in
`CpalOutput::open()`:

```
resonance panicked at ndk-context-0.1.1/src/lib.rs:72:30: android context was not initialized
```

cpal's oboe backend calls `ndk_context::android_context()` for the `JavaVM`
(`cpal-0.15.3/src/host/oboe/android_media.rs`) and oboe's Java interface calls it
again for the `Context`, which it hands to `getSystemService`, `getProperty`,
`getPackageManager` and `getDevices` (`oboe-0.6.1/src/java_interface/utils.rs`).
**Both pointers are required, and nothing initialises either**: no crate in the
dependency tree calls `initialize_android_context`, and Tauri's Rust side does no
JNI of its own (its Android glue is generated Kotlin calling wry's
`Java_…_Rust_*` externs).

This is a ticket rather than a line inside 19f-e because 19f-e's design is a
Media3 `Player` adapter **over this engine**: if the engine cannot open a device on
Android, the track has no foundation to stand on. It is also the first place the
project has needed `unsafe` since 19c, in a crate that forbids it.

## Phases

Owner, 2026-10-16: this is a long-term project with the next release in December,
so the bring-up is phased rather than landed in one step.

### Phase 1 — the NDK context, registered from Kotlin

Implemented in this slice, in this order:

1. `src-tauri/android-context/` — a new workspace member,
   `resonance-android-context`, holding the only `unsafe` code in the binary. It
   exists as a crate, not a module, because the app crate sets
   `unsafe_code = "forbid"` (a deliberate 19c decision) and a `forbid` lint cannot
   be relaxed by an inner `allow`; lints are per-package, so the boundary has to be
   a package. Every other file in the binary stays forbidden, enforced by the
   compiler rather than by review.
2. Its single JNI entry point, `Java_com_darkshadow_resonance_MainActivity_initAndroidContext`,
   resolves the `JavaVM` and pins the `Context` with a `GlobalRef` (leaked
   deliberately — `ndk_context` stores bare pointers, and the only thing keeping
   the jobject alive is that reference) and registers both.
3. `MainActivity.onCreate` passes **`applicationContext`**, not `this`: the
   registration cannot be undone, so it must not point at something a rotation can
   destroy. The call goes *after* `super.onCreate`, because that is where the
   generated `Rust` object initialises and `System.loadLibrary("resonance_lib")`
   runs.
4. Registration is idempotent on the Rust side. `initialize_android_context`
   **asserts** it is called once (`assert!(previous.is_none())`), and Android can
   call `onCreate` again for a recreated activity; an assertion failing inside a JNI
   call aborts the process rather than unwinding into Java. The guard is a unit
   test, not a comment.
5. Failures print (`RustStdoutStderr`, visible in logcat) and return instead of
   raising: this runs inside a JNI call, where a Rust panic aborts the app.
   Degrading to "the engine has no device" is the same behaviour as before this
   change, and it is what 19f-d-3b's fallback is built on.
6. **The app crate has to *name* the boundary crate, or the entry point is not in
   the binary at all.** A crate that exists only for a `#[no_mangle]` symbol the
   JVM calls is a crate nothing in Rust references, and rustc then never codegens
   it: the first build of this slice produced a `.so` whose `strings` contained
   wry's unrelated `run_on_android_context` and *not* this crate's own error text,
   and no `Java_…_initAndroidContext` in `.dynsym`. `src-tauri/src/lib.rs` therefore
   carries one Android-only line, `use resonance_android_context as _;`, which marks
   the crate reachable without importing a name. Verified after: the symbol is
   exported from the `.so` **inside the APK** (`T Java_com_darkshadow_resonance_MainActivity_initAndroidContext`)
   and the crate's strings are present.

#### Measured on the device (SM-M526B, arm64-v8a, Android 13, 2026-10-16)

The artifacts first. Both halves of the JNI pair are present: the `.so` **inside
the APK** exports the name above under `llvm-nm -D`, and `classes8.dex` in the same
APK contains `initAndroidContext` alongside
`Lcom/darkshadow/resonance/MainActivity;`. The `.so`'s shape is unchanged by all of
this (`U getauxval@LIBC`, `t init_have_lse_atomics`, 0 undefined `_Z*`, 0 exported
`_Z*`, `NEEDED` system-only), so the library that already loaded on the phone still
loads. Then the behaviour, with the instrument recorded in ticket 56 — `adb forward`
to the WebView's devtools socket, then `window.__TAURI_INTERNALS__.invoke` from
Playwright, driving the real command surface with no test build:

| Check                                       | Result                                                                     |
| ------------------------------------------- | -------------------------------------------------------------------------- |
| `adb install -r app-arm64-debug.apk` (534,560,295 B) | `Success`                                                         |
| app launches, after `force-stop` + relaunch | pid alive, logcat `-b crash` **empty**                                     |
| `audio_engine_start`                        | `{"sampleRate":44100,"channels":2}`                                        |
| logcat                                      | no `android context was not initialized`, no `UnsatisfiedLinkError`        |

That is the acceptance line: the same call returned
`System("the audio engine is not running")` before this slice. The context is
found, oboe gets its `JavaVM` _and_ its `Context`, and cpal opens a real AAudio
device at 44.1 kHz stereo. The path is live rather than merely initialised —
logcat shows the app's own stream being routed by `APM_AudioPolicyManager` to
`AUDIO_DEVICE_OUT_SPEAKER` when the engine starts.

### Phase 2 — the engine, measured on a phone

The numbers ticket 56 still owes, on Android rather than on the development box:
the device's rate and channel count (got: **`44100 Hz, 2 ch`**, above), the
underrun count after a real track, the pause-to-silence latency, and ticket 51's
`BufferSize::Default` vs `Fixed(n)` period table on AAudio.

**Blocked on the owner's library — and the block is now measured, not assumed.**
Every `audio_engine_load` on the phone returns

```text
Playback: Unsupported audio format: core (probe): no suitable format reader found
```

which is not a decoder problem. The id comes from the phone's cached library,
synced 2026-08-29; asking that same server for its own live library returns
`getScanStatus {"count":0,"folderCount":0}` and `getRandomSongs: []` — **the server
has no playable file at all**, and its DB holds exactly two `media_file` rows, both
`missing=1`. Fetching the app's own minted URL from the development box returns the
server's verdict rather than audio:

```text
HTTP 200, Content-Type: application/json
{"subsonic-response":{"status":"failed",…,"error":{"code":0,
 "message":"Internal Server Error: open /music/_smoketest/test_song.flac: no such file or directory"}}}
```

So the engine's fetch, the credentials, the route and the `stream://` minting are
all fine — the file is gone. Two consequences. Phase 2 needs the owner's music
present and re-scanned before a real track can load; no code change makes an empty
library playable. And the message itself is a defect, now **ticket 60** (fixed, and
verifiable against a stub server with no device): a server error envelope and a
truly unsupported codec are indistinguishable to the caller, which is what made
this look like a decoder problem at first.

### Phase 3 — 19f-e over it

ADR-0006's track: the in-repo Kotlin plugin, the Media3 `MediaSessionService`, the
`Player` adapter over the engine, the notification, audio focus, and the widget.

## Notes

- The panic is also evidence that the engine's failure semantics work on a real
  device: it killed only the engine thread and reached the caller as an error
  rather than taking the app down.
- `jni` is pinned to 0.21.1 and `ndk-context` to 0.1.1 because those are the
  versions already in the tree through cpal, oboe, tauri and wry — the boundary
  crate adds no new copies.
- **`adb reverse tcp:4533 tcp:4533` is what makes the phone's `http://localhost:4533`
  reach the development box's Navidrome, and it dies with the cable.** Measured: it
  was gone after the USB drop, and every stream on the phone was dead with it (the
  app is configured for `localhost`, which on a phone is the phone). The device-side
  listener is visible as `[::]:4533`, uid 2000, `st=0A` in `/proc/net/tcp6`; `toybox nc`
  from the device is not a usable probe (it exits 0 with an empty body either way),
  and `/proc/<pid>/maps` is `Permission denied` to the shell, so the reverse table
  and the server's own logs are the honest instruments.
