# 58 — the eval baseline is wall-clock, so a slower machine reads as a regression

Type: task (harness)
Status: needs-triage
Priority: P2
Owner: testing-performance-benchmarker
Blocked by: —

## Problem

`npm run eval` compares **absolute wall-clock medians** against a committed
baseline (`scripts/eval/baseline.json`, written by slice 17 on 2026-10-15) with
percentage thresholds (25 % default, 40 % seed, 5 % store size). Nothing in the
metric normalises for the machine the run happens on, so **time passing on a
slower box is indistinguishable from a code regression** — and the gate goes red
for everyone, which is how a ratchet stops being read at all.

Measured 2026-10-16 on this machine, three runs at an unchanged working tree:

| metric                  | baseline | now      | delta  |
| ----------------------- | -------- | -------- | ------ |
| library.seed_50k_ms     | 3.4 s    | 5.2–5.4 s | +53–58 % |
| library.albums_page_ms  | 0.50 ms  | 0.79–0.81 ms | +58–62 % |
| library.artists_page_ms | 0.06 ms  | 0.09 ms  | +56–64 % |
| library.search_top_ms   | 16.1 ms  | 26.0–26.3 ms | +62–64 % |
| library.db_bytes        | 32.1 MB  | 32.1 MB  | ±0.0 % |

## The control that settles it

The five columns above are not a code regression, and the way to know is to run
the evaluator **at the commit that wrote the baseline** — `1bf49df` (slice 17),
in a worktree, sharing the target dir so no dependency is rebuilt:

| metric                  | at `1bf49df` (its own baseline) | delta  |
| ----------------------- | ------------------------------- | ------ |
| library.seed_50k_ms     | 5.33 s                          | +55.9 % |
| library.albums_page_ms  | 0.92 ms                         | +82.3 % |
| library.artists_page_ms | 0.09 ms                         | +56.4 % |
| library.search_top_ms   | 26.13 ms                        | +62.5 % |

The baseline commit fails **its own baseline** by the same margin. Add that
`db_bytes` is byte-identical (the schema and the seeded data did not change at
all) and the reading is unambiguous: this box now runs the measured paths about
**1.5× slower** than it did when the numbers were captured, and every threshold
here is relative.

## Why this matters more than four red numbers

`docs/eval.md` rule 3 says a regression is *fixed or explicitly accepted, never
silently re-baselined* — and the same discipline applies to a baseline that has
quietly become machine-specific. A gate that is red for a reason nobody can act
on trains people to ignore it, which is exactly the failure mode the eval exists
to prevent. It also hides a real regression: a genuine +30 % on `search_top_ms`
is invisible inside the current +62 % drift.

## Direction (decide, do not guess)

1. **Normalise the metrics.** Measure a fixed calibration workload in the same
   run (a deterministic in-process loop over the already-seeded data) and report
   each timing as a **ratio to it**. A slower box moves numerator and denominator
   together, so the number becomes dimensionless and comparable across machines.
2. **Or gate on the calibration factor.** Record the run's measured reference in
   `results.json`; when it sits outside a band of the baseline's, `run.mjs`
   reports "baseline captured on a different machine state" and exits **0 with a
   cleared verdict** instead of failing — the same "say so instead of guessing"
   rule the audio work uses for an unknown transition.
3. Either way: a re-baseline that is really a *machine* re-baseline is written
   down as one in `results.json`/the commit, not passed off as a code change.

## Acceptance criteria

- On this box, `npm run eval` at an unchanged commit **exits 0**: either the
  metrics are normalised, or the mismatch with the baseline's machine state is
  reported in so many words.
- A genuine regression in a measured path (≥30 %) still fails the run — the
  signal is not bought by widening the thresholds.
- `docs/eval.md` states how a metric is normalised, and the registry is updated
  for any metric that gained a denominator.

## Tests required

- `run.mjs`'s comparison is a pure function of (baseline, results, calibration):
  a fabricated slow-machine results file clears the run; a fabricated slow
  *query* at the same calibration fails it.
- The seed's median-of-21 behaviour is unchanged, and `db_bytes` keeps its 5 %
  threshold (size is machine-independent — one metric that *should* stay
  absolute, which is what makes it the control above).

## CI gate

`npm run eval` (its own exit code), plus the usual per-slice gates.

## Evidence required

The two runs above (baseline commit vs HEAD, with `db_bytes` as the control), the
calibration numbers before/after the change, and the fabricated-fixture tests.
