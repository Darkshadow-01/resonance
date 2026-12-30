import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const script = fileURLToPath(new URL('./check-eval.mjs', import.meta.url));
const repoRoot = fileURLToPath(new URL('../..', import.meta.url));

const fixtureBaseline = `# Baseline

| metric | unit | reference baseline (2026-12-30) | what it measures |
| --- | --- | ---: | --- |
| \`library.seed_50k_ms\` | ms | 1000 | seed |
| \`library.db_bytes\` | bytes | 2000 | db |
| \`audio.eq_cpu_pct\` | % | 0.4 | eq |
`;

function withTemp(fn) {
  const dir = mkdtempSync(path.join(tmpdir(), 'resonance-perf-test-'));
  try {
    return fn(dir);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

function run(input, baseline = fixtureBaseline) {
  return withTemp((dir) => {
    const baselinePath = path.join(dir, 'eval.md');
    const inputPath = path.join(dir, 'eval-output.txt');
    writeFileSync(baselinePath, baseline);
    writeFileSync(inputPath, input);
    return spawnSync(process.execPath, [script, '--baseline', baselinePath, '--input', inputPath], {
      encoding: 'utf8',
    });
  });
}

const passOutput = [
  'running 3 tests',
  'EVAL {"metric":"library.seed_50k_ms","unit":"ms","value":1200}',
  'EVAL {"metric":"library.db_bytes","unit":"bytes","value":2010}',
  'EVAL {"metric":"audio.eq_cpu_pct","unit":"%","value":0.5}',
  'test result: ok.',
].join('\n');

test('passes and prints a comparison table when all metrics are within threshold', () => {
  const result = run(passOutput);
  assert.equal(result.status, 0, result.stderr + result.stdout);
  assert.match(result.stdout, /library\.seed_50k_ms/);
  assert.match(result.stdout, /library\.db_bytes/);
  assert.match(result.stdout, /PASS/);
});

test('fails when a metric exceeds its documented threshold', () => {
  // seed threshold is 40%: 1000 * 1.40 = 1400; 1401 must fail.
  const result = run('EVAL {"metric":"library.seed_50k_ms","unit":"ms","value":1401}\n' +
    'EVAL {"metric":"library.db_bytes","unit":"bytes","value":2000}\n' +
    'EVAL {"metric":"audio.eq_cpu_pct","unit":"%","value":0.4}\n');
  assert.equal(result.status, 1, result.stderr + result.stdout);
  assert.match(result.stdout + result.stderr, /REGRESSION/);
  assert.match(result.stdout + result.stderr, /library\.seed_50k_ms/);
});

test('uses the 25% default threshold for metrics without an override', () => {
  const baseline = `| metric | unit | reference baseline (2026-12-30) |
| --- | --- | ---: |
| \`custom.metric_ms\` | ms | 100 |
`;
  const atLimit = run('EVAL {"metric":"custom.metric_ms","unit":"ms","value":125}\n', baseline);
  assert.equal(atLimit.status, 0, atLimit.stderr + atLimit.stdout);
  const over = run('EVAL {"metric":"custom.metric_ms","unit":"ms","value":125.01}\n', baseline);
  assert.equal(over.status, 1, over.stderr + over.stdout);
});

test('fails when a baseline metric is missing from the eval output', () => {
  const result = run('EVAL {"metric":"library.db_bytes","unit":"bytes","value":2000}\n' +
    'EVAL {"metric":"audio.eq_cpu_pct","unit":"%","value":0.4}\n');
  assert.equal(result.status, 1, result.stderr + result.stdout);
  assert.match(result.stdout + result.stderr, /missing/i);
});

test('fails when an emitted metric has no documented baseline', () => {
  const result = run(passOutput + '\nEVAL {"metric":"new.metric_ms","unit":"ms","value":1}\n');
  assert.equal(result.status, 1, result.stderr + result.stdout);
  assert.match(result.stdout + result.stderr, /baseline/i);
});

test('fails on invalid EVAL JSON and unit mismatches', () => {
  const badJson = run('EVAL {not-json}\n' +
    'EVAL {"metric":"library.seed_50k_ms","unit":"ms","value":1000}\n' +
    'EVAL {"metric":"library.db_bytes","unit":"bytes","value":2000}\n' +
    'EVAL {"metric":"audio.eq_cpu_pct","unit":"%","value":0.4}\n');
  assert.equal(badJson.status, 1, badJson.stderr + badJson.stdout);

  const badUnit = run('EVAL {"metric":"library.seed_50k_ms","unit":"s","value":1000}\n' +
    'EVAL {"metric":"library.db_bytes","unit":"bytes","value":2000}\n' +
    'EVAL {"metric":"audio.eq_cpu_pct","unit":"%","value":0.4}\n');
  assert.equal(badUnit.status, 1, badUnit.stderr + badUnit.stdout);
  assert.match(badUnit.stdout + badUnit.stderr, /unit/i);
});

test('parses the committed docs/eval.md baseline table', () => {
  const result = withTemp((dir) => {
    const inputPath = path.join(dir, 'eval-output.txt');
    writeFileSync(inputPath, [
      'EVAL {"metric":"library.seed_50k_ms","unit":"ms","value":5043.825}',
      'EVAL {"metric":"library.db_bytes","unit":"bytes","value":34066432}',
      'EVAL {"metric":"library.albums_page_ms","unit":"ms","value":0.722}',
      'EVAL {"metric":"library.artists_page_ms","unit":"ms","value":0.071}',
      'EVAL {"metric":"library.search_top_ms","unit":"ms","value":23.802}',
      'EVAL {"metric":"audio.stream_start_ms","unit":"ms","value":10.846}',
      'EVAL {"metric":"audio.eq_cpu_pct","unit":"%","value":0.427}',
    ].join('\n'));
    return spawnSync(process.execPath, [
      script,
      '--baseline', path.join(repoRoot, 'docs/eval.md'),
      '--input', inputPath,
    ], { encoding: 'utf8' });
  });
  assert.equal(result.status, 0, result.stderr + result.stdout);
});

test('applies documented overrides for db bytes, stream start and eq CPU thresholds', () => {
  const baseline = `| metric | unit | reference baseline (2026-12-30) |
| --- | --- | ---: |
| \`library.db_bytes\` | bytes | 100 |
| \`audio.stream_start_ms\` | ms | 100 |
| \`audio.eq_cpu_pct\` | % | 1 |
`;
  const within = [
    'EVAL {"metric":"library.db_bytes","unit":"bytes","value":105}',
    'EVAL {"metric":"audio.stream_start_ms","unit":"ms","value":200}',
    'EVAL {"metric":"audio.eq_cpu_pct","unit":"%","value":1.5}',
  ].join('\n');
  assert.equal(run(within + '\n', baseline).status, 0);
  const overDb = [
    'EVAL {"metric":"library.db_bytes","unit":"bytes","value":105.01}',
    'EVAL {"metric":"audio.stream_start_ms","unit":"ms","value":200}',
    'EVAL {"metric":"audio.eq_cpu_pct","unit":"%","value":1.5}',
  ].join('\n');
  assert.equal(run(overDb + '\n', baseline).status, 1);
});
