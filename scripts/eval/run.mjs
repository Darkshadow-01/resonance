#!/usr/bin/env node
// Evaluation runner — see docs/eval.md.
//
// Runs the Rust eval cases, parses their `EVAL {json}` lines, writes
// scripts/eval/results.json, and compares against scripts/eval/baseline.json.
// Exits non-zero when a metric regresses beyond its threshold.
//
//   npm run eval          compare against the committed baseline
//   npm run eval:update   rewrite the baseline from this run
//
// Every metric currently recorded is "lower is better". A metric absent from
// the baseline is reported as new and never fails the run.

import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, '..', '..');
const baselinePath = join(here, 'baseline.json');
const resultsPath = join(here, 'results.json');

const update = process.argv.includes('--update');
const DEFAULT_THRESHOLD = 0.25; // 25% worse than baseline = regression

// Per-metric overrides where run-to-run noise is larger.
const THRESHOLDS = {
  'library.seed_50k_ms': 0.4,
  'library.db_bytes': 0.05,
  // Wall-clock for an asynchronous pipeline (fetch → probe → decode → ring),
  // not a single-threaded loop like the library metrics, so the useful signal
  // is a hang or an order-of-magnitude regression, not a 25 % wobble from a
  // scheduler hiccup on a shared runner.
  'audio.stream_start_ms': 1.0,
  // Realtime ratio of a single-threaded arithmetic loop; tighter than the
  // thread-handoff metric, wider than the library metrics because CPU
  // frequency scaling moves it between hosts.
  'audio.eq_cpu_pct': 0.5,
};

function runRustEval() {
  const result = spawnSync(
    'cargo',
    // `eval_` matches every eval case in the workspace — the library and
    // audio metrics in `src-tauri/core/src/eval.rs` (the only crate with
    // cases today; the workspace filter still catches any future crate) — so
    // a new metric is added to the baseline by
    // adding a case there, with no runner edit. `--workspace` because the two
    // halves live in two crates and `cargo test` alone runs only the root one.
    ['test', '--release', '--workspace', 'eval_', '--', '--nocapture'],
    { cwd: join(repo, 'src-tauri'), encoding: 'utf8' },
  );
  if (result.status !== 0) {
    process.stderr.write(result.stdout ?? '');
    process.stderr.write(result.stderr ?? '');
    throw new Error(`cargo test exited with code ${result.status}`);
  }
  return result.stdout ?? '';
}

function parseMetrics(stdout) {
  const metrics = {};
  for (const raw of stdout.split('\n')) {
    const match = /^EVAL (\{.*\})\s*$/.exec(raw.trim());
    if (!match) continue;
    const { metric, unit, value } = JSON.parse(match[1]);
    metrics[metric] = { unit, value };
  }
  return metrics;
}

function fmt(value, unit) {
  if (unit === 'bytes') {
    const mb = value / 1024 / 1024;
    return mb >= 1 ? `${mb.toFixed(1)} MB` : `${value.toFixed(0)} B`;
  }
  return `${value.toFixed(2)} ${unit}`;
}

const metrics = parseMetrics(runRustEval());
const names = Object.keys(metrics);
if (names.length === 0) {
  throw new Error('no EVAL metrics found in cargo output — did the eval test run?');
}

const results = { generatedAt: new Date().toISOString(), metrics };
writeFileSync(resultsPath, `${JSON.stringify(results, null, 2)}\n`);

if (update || !existsSync(baselinePath)) {
  writeFileSync(baselinePath, `${JSON.stringify(results, null, 2)}\n`);
  console.log(`baseline written (${names.length} metrics) → scripts/eval/baseline.json`);
  process.exit(0);
}

const baseline = JSON.parse(readFileSync(baselinePath, 'utf8')).metrics;
const regressions = [];
const rows = [];

for (const [name, { unit, value }] of Object.entries(metrics)) {
  const base = baseline[name];
  if (!base) {
    rows.push([name, fmt(value, unit), '—', 'new']);
    continue;
  }
  const threshold = THRESHOLDS[name] ?? DEFAULT_THRESHOLD;
  const limit = base.value * (1 + threshold);
  const deltaPct = ((value - base.value) / base.value) * 100;
  const verdict = value <= limit ? 'ok' : 'REGRESSED';
  if (verdict === 'REGRESSED') regressions.push(name);
  rows.push([
    name,
    fmt(value, unit),
    `${deltaPct >= 0 ? '+' : ''}${deltaPct.toFixed(1)}%`,
    verdict,
  ]);
}

const width = Math.max(...rows.map((r) => r[0].length));
console.log('\nmetric'.padEnd(width) + '   now            delta    verdict');
console.log('-'.repeat(width + 34));
for (const [name, now, delta, verdict] of rows) {
  console.log(name.padEnd(width) + `   ${now.padEnd(14)} ${delta.padEnd(8)} ${verdict}`);
}
console.log();

if (regressions.length > 0) {
  console.error(`eval: ${regressions.length} metric(s) regressed`);
  process.exit(1);
}
console.log('eval: no regressions');
