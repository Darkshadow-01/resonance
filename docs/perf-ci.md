# Phase 3 performance tracking CI

Ticket #23 wires performance tracking into the reusable `.github/workflows/ci.yml`
(PR, push and `workflow_call` from the release workflow). The committed desktop
baselines and measured reference numbers live in [`docs/eval.md`](./eval.md)
(ticket #20); the Android emulator baseline is owned by ticket #21 and is not
duplicated or depended on here.

| Job | What it does | Gate? |
| --- | --- | --- |
| `perf-core` | Runs `cargo test --release --workspace eval_ -- --nocapture`, parses every `EVAL {json}` line and compares it with the `reference baseline` table in `docs/eval.md` | **No** — `continue-on-error: true`, advisory summary/artifact |
| `perf-release-advisory` | Builds the stripped Linux release binary, reports its size, and (under Xvfb) reports external spawn-to-window + idle main/tree RSS/PSS | **No** — `continue-on-error: true`, advisory summary/artifact |
| `live-navidrome` | Existing optional Docker/Navidrome integration check | No — `if: vars.ENABLE_LIVE_NAVIDROME == 'true'`, isolated |

## Deterministic Rust core perf check

`perf-core` is the Phase 3 deterministic eval job. Its timing comparison is
**advisory** (`continue-on-error: true`): shared-runner timings are noisy, so a
threshold miss is reported in the job summary/artifact rather than failing PRs
or releases, while `library.db_bytes` and any repeated timing drift stay
visible. It runs the exact eval command documented
in `docs/eval.md` from `src-tauri/`, tees the raw output to `eval-output.txt`, then
runs:

```sh
node scripts/perf/check-eval.mjs --baseline docs/eval.md --input eval-output.txt
```

The parser reads the baseline dynamically from the `reference baseline` column
of the table in `docs/eval.md`, not a duplicate JSON file. Every metric recorded
is **lower is better**, and the regression allowance matches the thresholds
documented in `docs/eval.md`:

| Metric | Allowance over baseline |
| --- | ---: |
| default (any new metric added to the baseline table) | 25% |
| `library.seed_50k_ms` | 40% |
| `library.db_bytes` | 5% |
| `audio.stream_start_ms` | 100% |
| `audio.eq_cpu_pct` | 50% |

The script exits non-zero on a value above `baseline * (1 + allowance)`, a missing
EVAL metric, an EVAL metric with no documented baseline, a unit mismatch, invalid
EVAL JSON, or a duplicate metric. Because the job is advisory, that result is
reported in the job summary and the uploaded `core-eval-output` artifact rather
than blocking the workflow. Treat a visible regression as a prompt to rerun on
the reference machine or investigate; do not silently re-baseline.

The script also has hermetic tests (`node --test scripts/perf/*.test.mjs`) run by
`perf-core` before the cargo command:

```sh
node --test scripts/perf/check-eval.test.mjs scripts/perf/measure-release.test.mjs
```

### Updating the deterministic baseline

1. Run `cd src-tauri && cargo test --release --workspace eval_ -- --nocapture`.
2. Confirm the delta is a genuine improvement or an explicitly accepted
   trade-off with evidence (never update a baseline just to silence a regression).
3. Update the `reference baseline` value(s) in `docs/eval.md` in the **same
   commit**, with the reason in the commit message.
4. If an allowance itself must change, update both `THRESHOLDS` in
   `scripts/perf/check-eval.mjs` and the threshold text in `docs/eval.md`.

New metrics arrive as new `eval_*` cases in `src-tauri/core/src/eval.rs`; add
their row to the `docs/eval.md` table in the same change, never a placeholder.

## Advisory Linux release measurements

`perf-release-advisory` builds `src-tauri/target/release/resonance` with
`npm run tauri -- build --no-bundle` (the same release profile: LTO,
`opt-level = "s"`, stripped) and runs:

```sh
xvfb-run -a node scripts/perf/measure-release.mjs \
  --binary src-tauri/target/release/resonance \
  --baseline docs/eval.md \
  --iterations 3 --idle-seconds 5 \
  --json perf-ci/release-perf.json
```

The Markdown report is written to the job summary; the JSON report (samples,
medians, failures, artifact size) is uploaded as the `release-perf-advisory`
artifact. The job is `continue-on-error: true` and the script degrades honestly:

- **Artifact size is always reported** when the binary exists: exact bytes,
  MiB and percentage delta against `binary N bytes` in the reference-machine
  table of `docs/eval.md` (current baseline **22,802,136 bytes** for the stripped
  Linux release binary).
- **Cold start / RAM is measured only when it can be**: it needs `DISPLAY`
  (CI uses `xvfb-run`) and `xdotool` to wait for the visible `Resonance` window.
  Each of 3 iterations uses an isolated XDG/HOME profile and dead localhost proxy
  env (offline fast-fail, matching #20's method), waits 5 s idle, then reads
  `/proc` for main-process `VmRSS`, process-tree `VmRSS` and process-tree `PSS`.
  The report uses medians, never single runs.
- If `DISPLAY`/`xdotool` is unavailable, the app does not present a window
  within the timeout, or iterations fail, the summary states **not measured**
  with the reason and still reports artifact size; exit status stays 0. A build
  or missing-binary failure is also non-blocking because the job is
  `continue-on-error`.

The CI measurement is deliberately **external spawn-to-window**, not the in-app
Diagnostics `coldStartMs`: extracting the in-app Diagnostics export from a
headless run would mean another automation seam. It also does not sign in or
navigate to Home (no AT-SPI/UI automation), so idle memory reflects the
fresh-profile launch surface rather than #20's signed-in Home reading.
`docs/eval.md` remains the source of truth for `coldStartMs`, `firstPaintMs` and
main-process `rssMb` on the reference desktop machine; CI tracks the external
trend and tree memory as context.

### Mapping to the #20 desktop baseline

The #20 reference desktop baseline in `docs/eval.md` (reference machine,
2026-12-30, release build) is:

| Metric | #20 reference | v1 target | CI advisory mapping |
| --- | ---: | ---: | --- |
| Diagnostics `coldStartMs` (JS boot → interactive) | 42 ms median (max 79 ms) | <= 2000 ms | Not measured in CI; external spawn-to-window is reported as a different, coarser proxy |
| External spawn → AT-SPI window | 686 ms median (max 885 ms) | (context only) | `xvfb-run` + `xdotool` window time, median of 3 |
| Diagnostics `rssMb` (main process) | 204 MiB median (max 207 MiB) | <= 250 MiB | `/proc/<pid>/status` `VmRSS` of main process after idle, median of 3 |
| Process-tree RSS (sum) | 520.1 MiB median | (tracked separately) | `/proc` tree `VmRSS` sum after idle, advisory diagnostic |
| Process-tree PSS | 335.9 MiB median | (tracked separately) | `/proc/*/smaps_rollup` `Pss` tree sum after idle, advisory diagnostic |
| Stripped Linux release binary | 22,802,136 bytes | (trend) | `stat` size with delta against docs/eval.md |

Shared `ubuntu-latest` runners and Xvfb are not the reference desktop: absolute
numbers are not expected to match and are never gated. A visible regression is
a prompt to rerun the reference-machine measurement from #20, not a CI failure
or a reason to re-baseline from runner numbers.

### Mapping to the #21 Android baseline

Ticket #21 owns the Android release baseline on the documented
`openmirror-api34` emulator: cached cold start (< 120 ms where measurable), P99
frame time (<= 8.3 ms at 120 Hz), audio underrun checks, keyset paging and
bounded/downsampled image cache verification. Phase 3 CI does **not** run
Android performance measurements on shared runners (emulator timing there is not
a trustworthy gate); Phase 2 CI continues to cover the Android Gradle debug APK
and instrumentation suite. Reference #21's recorded baseline/method alongside
`docs/eval.md`; no uncommitted #21 values are assumed by this workflow.

### Updating advisory baselines

Artifact size is compared against the `binary N bytes` entry in
`docs/eval.md`'s reference-machine table, so a deliberate size change updates
that line in the same commit with the reason. Reference desktop numbers and
their hardware/OS/method are updated only from a fresh reference-machine
measurement (as in #20); never from shared-runner CI output. Android baseline
updates are owned by #21.
