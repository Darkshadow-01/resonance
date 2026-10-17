# 59 — The engine cannot open a device on Android, and 19f-e is a `Player` over it

Type: task
Status: in progress — phases 1 and 2 measured on the device; phase 3 (19f-e) staged
into e-1…e-7 on 2026-10-17 with **e-1 landed the same day** (host-verified in the built
APK), e-2…e-7 waiting for the cable since e-1 is the only host-claimable step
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

**Done on 2026-10-16**, on the same device and through the same instrument as
phase 1 (SM-M526B, arm64-v8a, Android 13; `adb forward` to the WebView's devtools
socket and Playwright driving the real command surface), against the APK carrying
ticket 60's fix and over `adb reverse tcp:4533 tcp:4533` to the development box's
Navidrome.

The library block was worked around rather than waited on. (It was measured, not
assumed, earlier the same day: the id came from the phone's cached library, synced
2026-08-29, and the same server's live library reported
`getScanStatus {"count":0,"folderCount":0}` with `getRandomSongs: []` — no
playable file at all — which is why every load reached symphonia with an error
envelope. Ticket 60 owns that classification, and ADR-0005 item 83 has the
evidence.) A temporary 60-second / 44.1 kHz / stereo FLAC was seeded into the
server's music folder
(`_engine_smoketest/smoke.flac`, isolated by an underscore directory, `missing=0`,
id `EtWpv5sZ7H79rBrwCWWi3o`), which Navidrome's folder watcher indexed in seconds
with no restart and no scan command. It was deleted again at the end of the pass,
so the library is as empty as it was found. A stand-in track measures the
*engine*; the owner's own music is still what a quality verdict needs.

| Check | Measured |
| --- | --- |
| `audio_engine_start` | `{"sampleRate":44100,"channels":2}` |
| `audio_engine_load` (real 60 s FLAC, through the app's own minted URL) | `{"durationSeconds":60,"device":{"sampleRate":44100,"channels":2},"gainDb":0}`, state `ready`, underruns `0` |
| `play` | state `playing`; position `19.637` after 20 s of wall clock, sampled every 2.5 s |
| `pause` held 4 s | position frozen at `19.637` (two samples four seconds apart, identical); underruns unchanged |
| `play` again | continues from `19.637` → `23.352` after 3 s |
| `stop` / `shutdown` | ok / `true` |
| underruns | `29` in 20 s, `35` in 24.3 s, `23` in a 15 s run sampled every 250 ms — a steady **~1.4/s**, never more than 2 in one 250 ms window |
| crash buffer | empty; no `UnsatisfiedLinkError`, no `android context was not initialized` |

**The device's own description of the stream** (logcat from the app's process,
plus `dumpsys media.audio_flinger` taken while it played):

```text
AudioStreamBuilder: rate = 44100, channels = 2, channelMask = 0x80000003, format = 5
AudioStreamBuilder: perfMode = 10, callback: ON with frames = 0
AudioStreamBuilder: build() MMAP not used because AAUDIO_PERFORMANCE_MODE_LOW_LATENCY not requested
OboeAudio: AudioStreamAAudio.open() format=2, sampleRate=44100, capacity = 4430
AudioFlinger: Client defaulted notificationFrames to 1476 for frameCount 4430
AudioFlinger: setMixerOutConfig select, mixer out f 5, s 48000, thread out f 4, s 48000
APM_AudioPolicyManager: getOutputForAttrInt returns output 21 … AUDIO_DEVICE_OUT_SPEAKER
```

So the default path — ticket 51's open question — is: **no low-latency request, no
MMAP; a 4430-frame buffer capacity (100.5 ms) consumed in 1476-frame notification
steps (33.5 ms), float32, on a device whose output thread runs 48 kHz**. The
engine's 44.1 kHz stream is resampled by the platform there, not by us. Both
numbers sit below the ring's 750 ms.

**The rate is exact, and three independent numbers say so.** `AudioTrack` logs
`stop(5968): called with 1025786 frames delivered`. The two playing windows, from
AAudio's own timestamps, are 20.151 s and 3.009 s = **23.160 s**, and
`23.160 × 44100 = 1,021,356`; add **4430** — one buffer capacity, delivered into
the buffer but never consumed when the stream stopped — and the total is
**1,025,786**, the logged count exactly. The pause in between consumed **zero**
frames, which is what makes "pause is silent" a measurement here rather than an
assumption: the same arithmetic shows the 4.05 s pause moved nothing. At the
AAudio layer the pause logged `AAudioStream_requestPause(s#2)` at the same instant
as the command and went `RUNNING → PAUSING`; it was still `PAUSING` when the
resume arrived (the stream never logged `PAUSED`), so the state *name* is not the
evidence — the frame count is.

**Ticket 60 proved against the real server, on the device.** Loading the id whose
file the server has lost (`_smoketest/test_song.flac`, `missing=1`) now returns

```text
Network: the server answered HTTP 200 without audio: Internal Server Error: open
/music/_smoketest/test_song.flac: no such file or directory
```

with the engine left `failed` — the server's own words, and a retryable kind
rather than a terminal one. Before ticket 60 the same call returned
`Playback: Unsupported audio format: core (probe): no suitable format reader found`.
That is the whole diagnosis cost of the earlier session, removed.

**The one open number is the underrun count, and it belongs to ticket 51.** The
ring is found short ~1.45 times a second — a steady one every ~700 ms, in singles
and pairs, never a burst — where the same engine on the development box reported
**1 in a whole run**. With a 750 ms ring and a 33.5 ms callback the ring holds
~22 callbacks, so the failure is *not* "a ring that cannot hold a period": it is
the producer not keeping the ring full, and the hand-off has three candidates,
deliberately not chosen between — fetch latency on the engine thread (the
transport here was USB `adb reverse`, which could not be timed from the device:
the WebView's CSP blocks a fetch to the server and the phone has no `curl`), the
consumer meeting the producer's `Mutex` (19c's documented `try_read` compromise
counts a held lock as an underrun), or scheduling on the phone. **Not fixed here
and not attributed.** What was not measured at all: whether it is audible —
nobody listened to the phone, so this pass claims neither clean nor glitched
playback.

Still owed to ticket 51: the `BufferSize::Default` **vs `Fixed(n)`** table (only
the `Default` cell exists, above) and a pause-to-silence figure in milliseconds
(the frame-count proof above bounds it but does not time the transition).

### Phase 3 — 19f-e over it

ADR-0006's track: the in-repo Kotlin plugin, the Media3 `MediaSessionService`, the
`Player` adapter over the engine, the notification, audio focus, and the widget. The
ADR prices it at ~10 days, so it is staged the way 19f-c and 19f-d were staged — each
step shippable on its own — because a single commit that declares permissions, adds a
service and retires a controller has no honest verification story.

| Step | What lands | Claimed by |
| --- | --- | --- |
| **e-1** | the in-repo plugin crate + its Android library module: `androidx.media3-session` (Apache-2.0), the service declaration in the manifest, `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_MEDIA_PLAYBACK` (API 34+), `WAKE_LOCK`, `POST_NOTIFICATIONS` — no behaviour yet | **landed 2026-10-17, host-verified in the built APK** (see below); nothing about running is claimed |
| **e-2** | the bridge — a `Player` adapter over the engine: `play/pause/seek/next/prev` and the queue down, `PlaybackState`/`MediaMetadata` up (the engine's `status` surface is already the source) | host tests on the Rust surface, **plus** one device run for the round trip |
| **e-3** | the service's lifecycle: foreground start, `startForeground` with the session, stop/restart, the `WAKE_LOCK` in practice | device: playback continues with the app backgrounded, the notification survives |
| **e-4** | audio focus: transient duck/pause on loss, resume on regain, becoming-noisy on unplug | device: an incoming call/alarm interrupts and resumes |
| **e-5** | the notification's transport actions and artwork from the existing `cover://` pipeline | device: actions work and art shows on the lockscreen |
| **e-6** | the widget: 2–3 sizes, one amber canon, light/dark (`AppWidgetProvider`) | device: sizes, theme, transport |
| **e-7** | retire `NativeAudioController` and `tauri-plugin-native-audio-api`; ticket 57's speed chip stays disabled on Android too | host: no remaining references + gates; device: the app still plays |

Two rules in the ordering, not preferences. **e-7 is last**, and only once e-3…e-5 are
device-confirmed: retiring the webview controller is the moment a broken service has no
fallback. And **e-1 is the only step whose claim is host-side**, so it is the only one
that can land while the phone is away (its manifest claim is checked in the packaged
APK, not on a device); e-2 onward wait for the cable, per the repo's rule that a change
validatable only on a device is not committed until the device confirms it. `adb devices`
has been empty since 2026-10-17.

**e-1 measured (2026-10-17), in the built APK rather than the source.**
`gen/android/tauri.settings.gradle` gains `include ':tauri-plugin-media-session'` with the
in-repo path, and the app's `tauri.build.gradle.kts` the matching
`implementation(project(…))`; the **packaged** manifest declares the four permissions and
the service (`com.darkshadow.resonance.mediasession.ResonanceMediaSessionService`,
`enabled=true`, `exported=false`, `foregroundServiceType=0x2` = mediaPlayback, with the
`androidx.media3.session.MediaSessionService` intent-filter); and the dex holds
`androidx/media3/session/MediaSessionService` (933 `media3/session` references) together
with `Lcom/darkshadow/resonance/mediasession/ResonanceMediaSessionService;`, so the
dependency resolved and the Kotlin compiled. Gates: `cargo fmt --all --check`,
`clippy --all-targets -- -D warnings`, `cargo test --lib` 651 passed / 3 ignored
(unchanged — a new crate with no tests), arm64 debug APK built (534,495,391 B).

Two choices belong to this step rather than to the ADR: Media3 is pinned to **1.4.1**,
the version `tauri-plugin-native-audio` already resolves, so the app's graph keeps exactly
one Media3 until e-7 retires that plugin (and 1.4.x is the line that still builds at this
project's Java 8 target); and the module takes **no `project(":tauri-android")`
dependency yet**, because nothing in it extends `app.tauri.plugin.Plugin` until e-2 adds
the plugin class. The discovery mechanism is worth writing down because it fails
silently: `tauri-build` finds a plugin's Gradle module by scanning the app's build
environment for `DEP_<LINKS>_ANDROID_LIBRARY_PATH`, which a plugin publishes only with
`links` in its manifest *and* a build script calling
`tauri_plugin::Builder::…android_path("android").build()` — so e-1's empty `COMMANDS` is
not why the build script exists, and dropping either half would leave the Kotlin out of
the APK without failing the build.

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
