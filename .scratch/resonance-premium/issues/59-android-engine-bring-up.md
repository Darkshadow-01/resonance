# 59 — The engine cannot open a device on Android, and 19f-e is a `Player` over it

Type: task
Status: ready-for-agent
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

**Verified statically, device run pending.** Both halves of the JNI pair are
measured in the packaged artifacts: the `.so` **inside the APK** exports the name
above under `llvm-nm -D`, and `classes8.dex` inside the same APK contains
`initAndroidContext` alongside `Lcom/darkshadow/resonance/MainActivity;`. The `.so`'s
shape is unchanged by all of this (`U getauxval@LIBC`, `t init_have_lse_atomics`,
0 undefined `_Z*`, 0 exported `_Z*`, `NEEDED` system-only), so the library that
already loaded on the phone still loads. What none of that can show is the
*behaviour*: that the JVM resolves the pair at runtime and that oboe then finds a
context.

#### Evidence required

On the phone: the app launches (crash buffer empty), `audio_engine_start` returns a
device payload instead of an error, and logcat has no `android context was not
initialized`. Reproduce with the instrument recorded in ticket 56 — `adb forward`
to the WebView's devtools socket, then `window.__TAURI_INTERNALS__.invoke` from
Playwright.

### Phase 2 — the engine, measured on a phone

The numbers ticket 56 still owes, on Android rather than on the development box:
the device's rate and channel count, the underrun count after a real track, the
pause-to-silence latency, and ticket 51's `BufferSize::Default` vs `Fixed(n)`
period table on AAudio. Needs the owner's library and login (Android secure
storage is session-only — ticket 49).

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
