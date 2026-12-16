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

- `src-tauri/src/eval.rs` holds the eval cases. Each prints one line:
  `EVAL {"metric":"…","unit":"…","value":…}`.
- `scripts/eval/run.mjs` runs them (`cargo test --release eval_ -- --nocapture`
  — the `eval_` prefix matches every case, so a new metric is added by adding a
  case in `eval.rs`, not by editing the runner), parses the lines, writes
  `scripts/eval/results.json` (gitignored) and compares against
  `scripts/eval/baseline.json` (committed).
- Thresholds: 25 % by default; `library.seed_50k_ms` 40 % and `library.db_bytes`
  5 % (tighter, because a schema change that bloats the store should be noticed).
- Timings are the **median of 21 runs**, so a scheduler hiccup cannot move them.

## Metric registry

Implemented now:

**Library scale**, over a synthetic 50,000-track library:

| metric                    | unit  | what it means                                             |
| ------------------------- | ----- | --------------------------------------------------------- |
| `library.seed_50k_ms`     | ms    | writing 50k tracks + 2k albums + 300 artists in one txn   |
| `library.db_bytes`        | bytes | store size at that scale (page_size × page_count)         |
| `library.albums_page_ms`  | ms    | `get_all_albums_inner` — a 50-row page, sorted by name    |
| `library.artists_page_ms` | ms    | `get_all_artists_inner` — a 50-row page, sorted by name   |
| `library.search_top_ms`   | ms    | `search_local_inner` — FTS5 lookup that must find its row |

**Audio**, over the same device-free engine every `audio::engine` test uses:

| metric                  | unit | what it means                                                       |
| ----------------------- | ---- | ------------------------------------------------------------------- |
| `audio.stream_start_ms` | ms   | `load(url)` → first decoded sample in the device ring, median of 21 |

`audio.stream_start_ms` is gated because it is **deterministic by construction**:
the source is a local `DownloadServer` (no network) and the output is `NullOutput`
(no sound card, so CI can run it), so what is left is the engine's own
fetch → probe → decode → ring latency rather than the host's. A gapless seam is
deliberately **not** a metric: the engine's seam inserts zero samples — it is
bit-identical to one continuous stream, asserted in `audio::engine` — so a
millisecond figure would measure the fixture, not the engine. That property stays
a hard assertion, not a number.

Declared, **not yet implemented** (or implemented in-app, not gated):

| metric                   | lands with | what it will measure                               |
| ------------------------ | ---------- | -------------------------------------------------- |
| `app.launch_ms`          | ADR-0005   | cold start to an interactive shell                 |
| `library.first_paint_ms` | Track B    | library view painted with a 50k library            |
| `library.scroll_fps`     | Track B    | sustained scroll frame rate (AmpSonic's claim, A3) |
| `app.rss_mb`             | Track B    | resident memory after browsing and playing         |
| `audio.eq_cpu_pct`       | ADR-0005   | CPU with the 10-band EQ engaged                    |

The CI harness above measures **library scale and one audio path in Rust**. Four of
the metrics in this registry are measured a different way — in-process, on real
hardware, reported through `Diagnostics → Export` (`src/lib/services/metrics.ts`)
rather than gated in CI, because a frame budget, an RSS figure or an EQ CPU
percentage read in a headless container is not the user's machine (the same reason
the glass probe reports rather than asserts a budget):

| in-app metric   | source                           | what it measures                       |
| --------------- | -------------------------------- | -------------------------------------- |
| `coldStartMs`   | `markInteractive` (root layout)  | bootstrap → interactive shell          |
| `firstPaintMs`  | `markFirstPaint` (library route) | bootstrap → first albums page resolved |
| `streamStartMs` | `recordStreamStart` (player)     | source set → first `onPlay` (audible)  |

So `audio.stream_start_ms` has **both** a gated Rust measurement (this harness,
device-free) and an in-app one (`streamStartMs`, the real `<audio>`/engine path on
the user's machine) — the gate guards the regression, the in-app number describes
the experience. `app.launch_ms` and `library.first_paint_ms` have only the in-app
measurement; `scroll_fps`, `rss_mb` and `eq_cpu_pct` have neither yet and stay
declared rather than pretending.

## Rules

1. A slice that changes a measured path runs `npm run eval` before committing.
2. A genuine improvement updates the baseline **in the same commit**, with the
   reason in the commit message.
3. A regression is either fixed or explicitly accepted — never silently
   re-baselined. If accepted, say why in the commit message.
4. New metrics arrive with a real measurement, never a placeholder value.
