# Desktop performance and evaluation baseline

The measured baselines that later changes must not regress, recorded on the
reference desktop machine in release mode. Targets from the v1 spec:

- release-build cold start to interactive: **<= 2 s** (`coldStartMs`)
- idle resident memory: **<= 250 MiB** (`rssMb`)

The existing Diagnostics/metrics instrumentation (`src/lib/services/metrics.ts`,
`/diagnostics`) is the source of truth for those two targets. This document also
records the deterministic Rust core eval suite and the guardrails for the
Phase 3 performance CI (ticket #23).

## Reference machine

Measured **2026-12-30** on the development desktop (Wayland session):

| | |
| --- | --- |
| OS | Fedora Linux 45.20261229.0 (Kinoite), x86_64 |
| Kernel | Linux 7.3.11-300.fc45.x86_64 |
| Desktop | KDE Plasma, KWin Wayland (`wayland-1`) with XWayland (`:0`) |
| CPU | AMD Ryzen 5 3550H with Radeon Vega Mobile Gfx, 4 cores / 8 threads, max 3.7 GHz |
| GPU | AMD Radeon Vega Mobile (`amdgpu`, eDP-1) + NVIDIA (`10DE:1F91`, HDMI-A-1) |
| RAM | 7.2 GiB (`MemTotal: 7,530,704 kB`) |
| WebKitGTK / GTK | 2.54.5 / 3.24.52 |
| Toolchain | Rust 1.99.0, Node v22.23.4, npm 10.9.9 |
| Build | `npm run tauri -- build --no-bundle` (release: LTO, `opt-level = "s"`, stripped; binary 22,802,136 bytes) |

## Measured release baseline (ticket #20)

Method: release binary built from `4faa6d2`; isolated XDG profile, signed-in
desktop shell (existing keyring credentials), empty local library, dead
localhost proxy env forcing background sync/update checks to fail fast and
deterministically offline, 10 s idle on Home before opening Diagnostics via
the command palette's **Diagnostics** command. Run 1 used a fresh
profile/cache; runs 2-5 reused that profile. The app was controlled through
AT-SPI because the host has no `xdotool`/Xvfb; external process-tree values
below are snapshots read from `/proc` for context.

| Run | Diagnostics `coldStartMs` | Diagnostics `firstPaintMs` | Diagnostics `rssMb` (main process) | External spawn -> AT-SPI window | External idle main RSS | External idle tree RSS (sum) | External idle tree PSS |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 (fresh profile) | 79 ms | 328 ms | 204 MiB | 885 ms | 205.6 MiB | 526.6 MiB | 343.4 MiB |
| 2 | 32 ms | 198 ms | 207 MiB | 636 ms | 207.5 MiB | 520.1 MiB | 335.9 MiB |
| 3 | 37 ms | 230 ms | 207 MiB | 547 ms | 207.4 MiB | 523.6 MiB | 339.2 MiB |
| 4 | 47 ms | 305 ms | 198 MiB | 834 ms | 203.6 MiB | 516.8 MiB | 333.0 MiB |
| 5 | 42 ms | 396 ms | 70 MiB* | 686 ms | 204.7 MiB | 515.0 MiB | 331.6 MiB |
| **Median** | **42 ms** | **305 ms** | **204 MiB** | **686 ms** | **205.6 MiB** | **520.1 MiB** | **335.9 MiB** |

\* Run 5's `rssMb` read 70 MiB only after navigating to Diagnostics: the
shared dev machine was under memory pressure from other running workloads
(available RAM ~0.7 GiB, swap active), so pages were paged out during the run
(the external main RSS sampled at idle Home before opening Diagnostics was
still 204.7 MiB). The conservative idle baseline is the external main RSS
column (median 205.6 MiB). All five runs are below both targets.

Other Diagnostics rows in the same runs: EQ CPU 0.29-0.44% of one core
(median 0.35%), queue restore 4-11 ms, backend panics 0, engine start failures
0, playback failures 0.

**Verdict against existing instrumentation:** both targets pass with room to
spare:

- **Cold start**: median 42 ms, max 79 ms vs **2000 ms** target. Even the
  external spawn-to-AT-SPI-window observation (median 686 ms, max 885 ms)
  stays under 2 s.
- **Idle RAM**: median 204 MiB / max 207 MiB vs **250 MiB** target.

### Scope and limitations

- `coldStartMs` is measured by `markInteractive()` from **JS module evaluation
  to the root layout's `onMount`**. It deliberately excludes process spawn,
  Rust/Tauri init and WebKit startup; those are covered only by the advisory
  external spawn-to-window observation above (which is an AT-SPI registration
  time, not a true first-paint timestamp).
- `rssMb` is `resonance_core::perf::process_rss_mb()`: Linux
  `/proc/self/status` `VmRSS` of the **main app process only**, matching the
  Diagnostics label "Resident memory — app process RSS". The WebKit renderer
  and network process are separate processes: at idle Home the process tree
  measured **~516-527 MiB RSS / ~332-343 MiB PSS** across
  `resonance` (~205 MiB RSS / ~129 MiB PSS), `WebKitWebProcess`
  (~261-270 MiB RSS / ~185-194 MiB PSS) and `WebKitNetworkProcess`
  (~51 MiB RSS / ~21 MiB PSS). This is a measurement-scope gap, not a miss
  against the existing metric; if the whole-tree footprint becomes the
  product target, ticket #23 should track tree PSS separately and a follow-up
  should investigate WebKit renderer memory.
- The clean baseline uses an empty local library and a dead localhost proxy
  so background sync/update checks fail fast instead of contacting a live
  Navidrome/network; real libraries and online checks can add memory/CPU.
  The reference machine was shared with other active build/emulator jobs
  while these numbers were captured (available RAM ~0.7 GiB, swap active), so
  page reclaim can occasionally lower a sample (run 5). Take repeated launches
  and compare medians, and prefer the idle-Home reading over a single
  post-navigation sample.

## Deterministic Rust eval suite

The core metrics are ordinary `cargo test` cases in
`src-tauri/core/src/eval.rs`. Each prints one machine-readable line:

```sh
cd src-tauri
cargo test --release --workspace eval_ -- --nocapture
# -> EVAL {"metric":"library.seed_50k_ms","unit":"ms","value":...}
```

The historical `scripts/eval` runner and `npm run eval` scripts were removed
when the repo was stripped to app core (the `.gitignore` entry for
`/scripts/eval/results.json` remains). Ticket #23 owns restoring deterministic
core perf checks in CI; the committed baseline lives in this document.

Historical baseline is the removed runner's committed baseline (median of 21
runs per metric, `library.seed_50k_ms` a single seed run). Reference baseline
is the median of **5 invocations** of the eval binary on the reference machine
on 2026-12-30 (`library.seed_50k_ms` is one 50,000-track seed run per
invocation; the read paths and audio metrics already median 21 samples inside
one invocation):

| metric | unit | historical baseline (2026-10-15) | reference baseline (2026-12-30) | what it measures |
| --- | --- | ---: | ---: | --- |
| `library.seed_50k_ms` | ms | 3417.138 | 5043.825 | writing 50k tracks + 2k albums + 300 artists in one txn |
| `library.db_bytes` | bytes | 33677312 | 34066432 | store size at that scale (`page_size * page_count`) |
| `library.albums_page_ms` | ms | 0.503 | 0.722 | `get_all_albums_inner` — 50-row page sorted by name |
| `library.artists_page_ms` | ms | 0.055 | 0.071 | `get_all_artists_inner` — 50-row page sorted by name |
| `library.search_top_ms` | ms | 16.082 | 23.802 | `search_local_inner` — FTS5 lookup |
| `audio.stream_start_ms` | ms | 7.294 | 10.846 | `load(url)` → first decoded sample in device ring |
| `audio.eq_cpu_pct` | % | 0.29 | 0.427 | 10-band EQ DSP at realtime 48 kHz stereo, % of one core |

The reference measurements were captured while the shared reference machine
was loaded (Android emulator and other build jobs active), so absolute times
are noisy and pessimistic; `library.db_bytes` is deterministic (identical in
all 5 runs, +1.2% from the historical baseline). For ticket #23, the
CI comparison against these 2026-12-30 timings is advisory only (shared-runner
timings are noisy and not portable absolute gates across differently loaded
hosts); pin a same-runner baseline if timing is ever made blocking.

The tests also assert loose hang/catastrophe ceilings (`albums`/`artists`/
`search` < 1000 ms, `stream_start` < 2000 ms, `eq_cpu_pct` finite and
< 1000%). Fine-grained regression thresholds from the old runner: 25 % by
default, `library.seed_50k_ms` 40 %, `library.db_bytes` 5 %,
`audio.stream_start_ms` 100 % (thread handoff), `audio.eq_cpu_pct` 50 %
(single-threaded arithmetic ratio, host-clock dependent). Every metric recorded
is **lower is better**. A gapless seam is deliberately not a metric: the
engine's seam is bit-identical to one continuous stream and is asserted as a
property in `audio::engine`.

## Reported in-app (`Diagnostics → Export`)

Environment-bound numbers are measured **in the app, on the user's machine**,
through `/diagnostics` (hidden route, command palette → Diagnostics;
`src/lib/services/metrics.ts`), not gated in CI:

| registry metric | in-app field / row | source | what it measures |
| --- | --- | --- | --- |
| `app.launch_ms` | `coldStartMs` | `markInteractive` (root layout `onMount`) | bootstrap → interactive shell |
| `library.first_paint_ms` | `firstPaintMs` | `markFirstPaint` (root page first albums page resolved) | bootstrap → first albums page resolved |
| `library.scroll_fps` | `frameFps` | `sampleScrollActivity` + panel sampler | 500 ms rAF windows' FPS while scrolling / panel open |
| `app.rss_mb` | `rssMb` | `get_process_rss_mb` (`resonance_core::perf::process_rss_mb`) | Linux `/proc/self/status` VmRSS of the app process |
| `audio.eq_cpu_pct` | `eqCpuPct` | `get_eq_cpu_pct` (`resonance_core::perf::eq_cpu_pct`) | same EQ probe on the user's own CPU |
| `app.stream_start_ms` | `streamStartMs` | `recordStreamStart` (player) | source set → first `onPlay` (audible) |
| `library.search_local_p95_ms` | `searchLocalMs` p95 | `recordSearchLocal` (`queries.searchLocal`) | local FTS search latency |
| `app.ipc_p95_ms` | `ipcMs` p95 | `recordIpc` (`discovery.ts` invoke wrapper) | discovery command round-trips |
| `app.queue_restore_ms` | `queueRestoreMs` p95 | `recordQueueRestore` (player startup restore) | queue restore latency |
| `sync.albums_per_min` | `syncAlbumsPerMin` | `recordSyncAlbumsPerMin` (`sync.ts`) | sync throughput per completed albums phase |
| `playback.errors` | `playbackErrorsByCause` / total | `recordPlaybackError` (`player.handlePlaybackError`) | playback failures by classified cause |
| `app.engine_start_failures` | `engineStartFailures` | `recordEngineStartFailure` (root layout) | times native audio device failed and browser fallback was used |
| `app.panic_count` | `panicCount` | `get_panic_count` (Rust panic hook) | backend panics this session |
| (extra) | `recentErrors` | `getErrorLog` (`errorLog.ts`) | sanitized webview failures this session |

All probe logic lives in `src-tauri/core/src/perf.rs`; the Tauri commands in
`src-tauri/src/commands/perf.rs` are thin adapters. Metrics are process-local
in-memory rings only — no storage, upload or telemetry.

## Guardrails for ticket #23 (Phase 3 perf CI)

Workflow jobs, local commands, and how advisory CI results map to these
baselines are documented in [`docs/perf-ci.md`](./perf-ci.md).

1. **Deterministic Rust core checks run and report (advisory gate):** run
   `cargo test --release --workspace eval_ -- --nocapture`, parse the
   `EVAL {json}` lines, compare against the current baseline above using the old
   thresholds, and report any regression beyond threshold in the job summary and
   artifact. The `perf-core` job is `continue-on-error: true` so shared-runner
   noise does not block PRs or releases; keep the eval visible and investigate
   failures rather than ignoring them. New metrics arrive as new `eval_*` cases
   in `eval.rs`, never as placeholders.
2. **Desktop release measurements are advisory:** record Linux release
   cold-start (`coldStartMs`), first paint (`firstPaintMs`) and main-process
   RSS (`rssMb`) from repeated launches against the reference targets
   (<= 2000 ms, <= 250 MiB); report the machine/OS and build profile alongside
   them. Shared CI runners are noisy, so do not fail PRs on advisory desktop
   numbers — make regressions visible in the job summary/artifacts and compare
   medians, not single runs. Track the process-tree PSS separately as an
   advisory diagnostic if the whole-app target is adopted.
3. **Record artifact size:** publish the release binary size (current
   baseline 22,802,136 bytes for the stripped Linux release binary) as an
   advisory trend.
4. **Rules:** a slice that changes a measured path runs the deterministic eval
   before committing; a genuine improvement updates the baseline in the same
   commit with the reason in the commit message; a regression is fixed or
   explicitly accepted with evidence — never silently re-baselined.

## Android emulator baseline (ticket #21)

Measured **2026-12-30** on the documented `openmirror-api34` AVD. This is an
**emulator baseline, not phone hardware**; absolute timings are advisory and
real-device tuning is explicitly deferred. Targets from the v1 spec:

- cached cold start: **< 120 ms where measurable**
- P99 frame time: **<= 8.3 ms at 120 Hz**
- audio underruns during scroll/sync/playback: **0**
- keyset paging only; bounded/downsampled image cache

### Reference environment

| | |
| --- | --- |
| AVD | `openmirror-api34` (Android 14 / API 34, x86_64), serial `emulator-5554` |
| Emulator flags | `-no-window -no-boot-anim -no-snapshot -no-snapshot-save -gpu off -port 5554` (headless; software GL, as hardware/SwiftShader modes are unstable in this environment — see #8 baseline) |
| Display | 1080x2340, 440 dpi, **60 Hz only** (SurfaceFlinger exposes a single 60 Hz mode; no 120 Hz mode) |
| Host | Shared Fedora Linux desktop; host load average ~8 during the captured runs, ~0.3-1.9 GiB RAM available with swap active |
| Build | `:app:assembleRelease` (R8 minified + resource shrunk, release `isMinifyEnabled = true`), signed with the local debug keystore only to install on the emulator; APK 21,527,583 bytes |
| Toolchain | `ANDROID_HOME=$HOME/Android/Sdk`, Gradle wrapper offline, JDK 21, NDK `27.1.12297006` |

All `adb` commands below were pinned with `adb -s emulator-5554`
(`ANDROID_SERIAL=emulator-5554`). The emulator was left at default animation
scales. Because the host is shared and memory-pressured, take medians of
repeated runs; single samples are noisy.

### Cold start

Method: `StartupMetrics` (logcat tag `ResonanceStartup`) records, on the first
frame draw, `cachedBootstrapMs` (Application `onCreate` start -> cached
core + credentials ready), with breakdown `coreHydratedMs` (cached SQLite /
snapshot hydration) and `credentialRestoreMs` (Android Keystore decrypt +
`restoreServer`), plus `appToFirstFrameMs` and `processToFirstFrameMs`
(`Process.getStartUptimeMillis()` -> first draw). For each sample:
`am force-stop com.darkshadow.resonance`, clear logcat,
`am start -W -n com.darkshadow.resonance/.MainActivity`, read the tag.

| State | n | `cachedBootstrapMs` median (range) | vs < 120 ms |
| --- | ---: | --- | --- |
| Fresh/cached onboarding, no saved vault entry (after lazy Keystore fix) | 6 | **114.5 ms** (84-187) | pass (median) |
| Fresh/cached onboarding, no saved vault entry (before lazy Keystore fix) | 6 | 135 ms (58-164) | noisy near-miss |
| Returning user, saved credentials + 32-album/64-track synced catalog | 6 | **182.5 ms** (155-259): `coreHydratedMs` median 134.5 ms + `credentialRestoreMs` median 50 ms | **miss** on this emulator |

On the returning-user run `appToFirstFrameMs` was 873-1162 ms (median 990 ms)
and `processToFirstFrameMs` 1092-1516 ms (median 1300 ms), dominated by
software-rendered Compose/GL on this headless emulator; those figures are
recorded as context, not as a hardware cold-start verdict.

Optimisation applied: `ServerCredentialStore` now lazily initialises
`AndroidKeyStore` instead of loading it in every `Application.onCreate`; when
no vault blob exists the Keystore is never touched (raised the fresh cached
median from 135 ms to 114.5 ms and removed an unconditional Keystore load from
startup). The returning-user path still pays cached SQLite/library hydration
plus an unavoidable Keystore AES-GCM decrypt on the main thread; on this
loaded/software-GPU emulator that is a measured miss against 120 ms, with the
breakdown as evidence. Moving credential restore off the startup path or
shrinking native hydration is deferred to real-device tuning (explicit v1
scope deferral); do not re-baseline from this noisy emulator as if it cleared
the target.

### Frame time

Method: release build, seeded library (32 albums synced via the fixture server,
then release reinstalled over preserving app data), one warm-up scroll pass,
then `adb shell dumpsys gfxinfo com.darkshadow.resonance reset`, six up + three
down `input swipe` gestures over the album grid (120 ms each), and
`dumpsys gfxinfo com.darkshadow.resonance`.

Measured result: **40 frames rendered, 40 janky (100%)**, 50th/90th/95th/99th
percentile frame draw times **133 / 200 / 250 / 250 ms**; all 40 frames flagged
"Slow issue draw commands", GPU histogram reported software-rendering
placeholder values on 38/40 frames.

This is an environment ceiling, **not** a hardware verdict: the AVD display
only exposes 60 Hz and runs with `-gpu off` software GL, so neither 120 Hz nor
an 8.3 ms frame budget can be exercised here. The P99 <= 8.3 ms target remains
**unverified on this emulator** and is deferred to real 120 Hz device profiling
(explicitly allowed by the v1 spec). Guardrail: rerun the same `gfxinfo`
method on 120 Hz hardware; the emulator can only be used for same-host smoke
comparison, and any performance claim must say whether GPU was software or
hardware.

### Audio underruns

Method: the raw JNI meter array now exposes `underrun_count` as the fifth
`Long` (`[isPlaying, positionMs, bufferedMs, durationMs, underrunCount]`);
Instrumentation assertions require 0 underruns in local playback, remote
original/transcode/buffered-only streaming, and offline Download playback.
The Rust FFI engine also prefills a bounded (~170 ms at 48 kHz stereo) ring
cushion before `is_playing` on load and seek so the first OS audio pull never
observes an empty ring. Results:

| Check | Result |
| --- | --- |
| `cargo test --workspace` (native, incl. new `first_pull_after_load_and_seek_does_not_underrun`, gapless/seek/buffered tests) | pass |
| `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` | pass |
| `LocalPlaybackInstrumentationTest` (Oboe on emulator) | OK 1 test, underrun_count 0 |
| `RemoteStreamingInstrumentationTest` (original FLAC/AAC/MP3, transcode, buffered-only) | OK 4 tests, underrun_count 0 |
| `OfflineDownloadsInstrumentationTest` (offline downloaded playback) | OK 2 tests, underrun_count 0 |
| `FidelityInstrumentationTest` | OK 2 tests |
| Full debug instrumentation suite after `pm clear` | **OK (50 tests)**, 141.7 s on emulator-5554 |
| `LocalPlaybackInstrumentationTest` while injecting touch swipes over the screen | OK, underrun_count 0 |

Scope note: these runs verify zero underruns across playback, streaming, seek
and offline-download paths with the UI process active; a combined
scroll/sync-plus-playback hardware trace on a real device is deferred with the
120 Hz frame profiling.

### Keyset paging

Implementation: `AlbumPager` calls `CoreClient.albumsPage(serverId, limit,
cursor)` -> Rust `albums_page` in `resonance-store/src/queries.rs`, which uses
a keyset `WHERE (sort_name > ?2 OR (sort_name = ?2 AND id > ?3)) ORDER BY
sort_name, id` query with `LIMIT + 1` lookahead (page size 12, in-memory cap
500 albums). No offset paging and no whole-catalog load.

Verified by `ServerLibraryFlowTest` on the emulator: 32 synced albums load as
12 + 12 + 8 items with distinct ids in order, `nextCursor` set on pages 1-2,
and `endReached = true` / `loading = false` on page 3. Reopen offline keeps the
same catalog.

### Bounded/downsampled image cache

`CoverArtLoader` configures Coil's singleton with a memory cache bounded to
15% of the app heap and a 64 MiB disk cache (`cacheDir/cover-art-cache`),
separate from the 10 GB Download cap. `CoverArtCacheInstrumentationTest`
asserts on device that memory max size is positive and <= 15% of
`Runtime.maxMemory()`, disk max size is exactly 64 MiB, and requesting a
128x128 decode of a 1024x1024 PNG with `Precision.EXACT` returns a 128x128
bitmap smaller than 4 MiB (verified downsampled). Result: OK 1 test on
`emulator-5554`.

### Guardrails for future Android tracking

- Android measurements stay **advisory/manual**; Phase 3 CI does not gate on
  emulator timing (shared runner emulator values are not trustworthy — see
  [`docs/perf-ci.md`](./perf-ci.md)).
- Rerun with the release build, pinned serial, and record AVD flags/GPU mode,
  host load, display refresh modes and sample count alongside numbers. Never
  compare a software-GL `-gpu off` run to a hardware 120 Hz target as a pass.
- Re-measure with `StartupMetrics` logcat (`cachedBootstrapMs`),
  `dumpsys gfxinfo ... framestats`/percentiles, and the underrun meter
  assertions in `LocalPlaybackInstrumentationTest`,
  `RemoteStreamingInstrumentationTest` and
  `OfflineDownloadsInstrumentationTest`. Keep keyset paging and the 15%/64 MiB
  Coil bounds unless a measured change updates this doc in the same commit.
- Update this section only from a fresh emulator/hardware run with method and
  environment recorded; never silently re-baseline a regression.
