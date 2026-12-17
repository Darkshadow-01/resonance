# Evaluation harness

The measured baselines the 60-day plan must not regress. Built before the
features (Andrej), run as ordinary tests (so they cannot rot), reported as
numbers rather than adjectives (Matt), and one metric set per change (poteto).

```sh
npm run eval          # measure and compare against the committed baseline
npm run eval:update   # rewrite the baseline from this run
```

`npm run eval` exits non-zero when any metric is worse than its baseline beyond
its threshold. Every metric recorded today is **lower is better**.

## How it works

- `src-tauri/core/src/eval.rs` holds the eval cases. Each prints one line:
  `EVAL {"metric":"…","unit":"…","value":…}`.
- `scripts/eval/run.mjs` runs them (`cargo test --release --workspace eval_ -- --nocapture`
  — the `eval_` prefix matches every case, so a new metric is added by adding a
  case in `eval.rs`, not by editing the runner), parses the lines, writes
  `scripts/eval/results.json` (gitignored) and compares against
  `scripts/eval/baseline.json` (committed).
- Thresholds: 25 % by default; `library.seed_50k_ms` 40 %, `library.db_bytes`
  5 % (tighter, because a schema change that bloats the store should be noticed),
  `audio.stream_start_ms` 100 % (thread handoff) and `audio.eq_cpu_pct` 50 %
  (single-threaded arithmetic ratio, host-clock dependent).
- Timings are the **median of 21 runs**, so a scheduler hiccup cannot move them.

## Metric registry

Gated in the Rust harness (`npm run eval`):

**Library scale**, over a synthetic 50,000-track library:

| metric                    | unit  | what it means                                             |
| ------------------------- | ----- | --------------------------------------------------------- |
| `library.seed_50k_ms`     | ms    | writing 50k tracks + 2k albums + 300 artists in one txn   |
| `library.db_bytes`        | bytes | store size at that scale (page_size × page_count)         |
| `library.albums_page_ms`  | ms    | `get_all_albums_inner` — a 50-row page, sorted by name    |
| `library.artists_page_ms` | ms    | `get_all_artists_inner` — a 50-row page, sorted by name   |
| `library.search_top_ms`   | ms    | `search_local_inner` — FTS5 lookup that must find its row |

**Audio**, over the same device-free engine every `audio::engine` test uses:

| metric                  | unit | what it means                                                        |
| ----------------------- | ---- | -------------------------------------------------------------------- |
| `audio.stream_start_ms` | ms   | `load(url)` → first decoded sample in the device ring, median of 21  |
| `audio.eq_cpu_pct`      | %    | 10-band EQ DSP at realtime (48 kHz stereo), % of one core, median 21 |

`audio.stream_start_ms` is gated because it is **deterministic by construction**:
the source is a local `DownloadServer` (no network) and the output is `NullOutput`
(no sound card, so CI can run it), so what is left is the engine's own
fetch → probe → decode → ring latency rather than the host's. `audio.eq_cpu_pct`
runs `resonance_core::perf::eq_cpu_pct` — the same ten-band `Eq` the audio thread
owns, on a shaped preset over a fixed 440 Hz buffer, no device and no threads —
and reports elapsed time over audio duration as a percentage of one core. A
gapless seam is deliberately **not** a metric: the engine's seam inserts zero
samples — it is bit-identical to one continuous stream, asserted in
`audio::engine` — so a millisecond figure would measure the fixture, not the
engine. That property stays a hard assertion, not a number.

## Reported in-app (`Diagnostics → Export`)

Environment-bound numbers are measured **in the app, on the user's machine**, and
reported through `/diagnostics` (hidden route, command palette → Diagnostics;
`src/lib/services/metrics.ts`), not gated in CI: a frame budget or a resident-memory
figure read in a headless container is not the user's machine:

| registry metric          | in-app field / row | source                                                        | what it measures                                   |
| ------------------------ | ------------------ | ------------------------------------------------------------- | -------------------------------------------------- |
| `app.launch_ms`          | `coldStartMs`      | `markInteractive` (root layout `onMount`)                     | bootstrap → interactive shell                      |
| `library.first_paint_ms` | `firstPaintMs`     | `markFirstPaint` (home/library first albums page resolved)    | bootstrap → first albums page resolved             |
| `library.scroll_fps`     | `frameFps`         | `sampleScrollActivity` (scroll quiet window) + panel sampler  | 500 ms rAF windows' FPS while scrolling / open     |
| `app.rss_mb`             | `rssMb`            | `get_process_rss_mb` (`resonance_core::perf::process_rss_mb`) | Linux `/proc/self/status` VmRSS of the app process |
| `audio.eq_cpu_pct`       | `eqCpuPct`         | `get_eq_cpu_pct` (`resonance_core::perf::eq_cpu_pct`)         | same EQ probe as the gate, on the user's own CPU   |
| (extra)                  | `streamStartMs`    | `recordStreamStart` (player)                                  | source set → first `onPlay` (audible)              |

So `audio.stream_start_ms` and `audio.eq_cpu_pct` each have **both** a gated Rust
measurement (this harness, device-free) and an in-app one on the real path — the
gate guards the regression, the in-app number describes the experience. The
scroll sampler is reference-counted and released after a quiet second, so its rAF
loop never runs during idle use. All probe logic lives in
`src-tauri/core/src/perf.rs`; the Tauri commands in `src-tauri/src/commands/perf.rs`
are thin adapters.

## Rules

1. A slice that changes a measured path runs `npm run eval` before committing.
2. A genuine improvement updates the baseline **in the same commit**, with the
   reason in the commit message.
3. A regression is either fixed or explicitly accepted — never silently
   re-baselined. If accepted, say why in the commit message.
4. New metrics arrive with a real measurement, never a placeholder value.
