import test from 'node:test';
import assert from 'node:assert/strict';
import { chmodSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const script = fileURLToPath(new URL('./measure-release.mjs', import.meta.url));
const repoRoot = fileURLToPath(new URL('../..', import.meta.url));

function withTemp(fn) {
  const dir = mkdtempSync(path.join(tmpdir(), 'resonance-release-test-'));
  try {
    return fn(dir);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

function makeBinary(dir, bytes = 100, body = '#!/bin/sh\nsleep 30\n') {
  const file = path.join(dir, 'resonance');
  if (body === null) {
    writeFileSync(file, Buffer.alloc(bytes, 1));
  } else {
    writeFileSync(file, body);
    chmodSync(file, 0o755);
  }
  return file;
}

function run(dir, args, extraEnv = {}) {
  return spawnSync(process.execPath, [script, ...args], {
    encoding: 'utf8',
    env: { ...process.env, DISPLAY: '', ...extraEnv },
    timeout: 15000,
  });
}

test('reports artifact size and skips cold-start cleanly without a display', () => {
  withTemp((dir) => {
    const baselinePath = path.join(dir, 'eval.md');
    writeFileSync(baselinePath, '| Build | release; binary 20,000 bytes |\n');
    const binary = makeBinary(dir, 120, null);
    const jsonPath = path.join(dir, 'out', 'release-perf.json');
    const result = run(dir, [
      '--binary', binary,
      '--baseline', baselinePath,
      '--iterations', '1',
      '--idle-seconds', '0',
      '--json', jsonPath,
    ]);
    assert.equal(result.status, 0, result.stderr + result.stdout);
    assert.match(result.stdout, /Advisory Linux release perf/);
    assert.match(result.stdout, /120 bytes/);
    assert.match(result.stdout, /20,000 bytes/);
    assert.match(result.stdout, /not measured/i);
    const report = JSON.parse(readFileSync(jsonPath, 'utf8'));
    assert.equal(report.artifact.bytes, 120);
    assert.equal(report.artifact.baselineBytes, 20000);
    assert.equal(report.coldStart.reason.includes('DISPLAY'), true);
  });
});

test('fails clearly when the release binary does not exist', () => {
  withTemp((dir) => {
    const result = run(dir, ['--binary', path.join(dir, 'missing')]);
    assert.equal(result.status, 1, result.stderr + result.stdout);
    assert.match(result.stderr, /missing|not found|ENOENT/i);
  });
});

test('measures external spawn-to-window and process RSS/PSS when a display and xdotool exist', () => {
  withTemp((dir) => {
    const binDir = path.join(dir, 'bin');
    mkdirSync(binDir);
    const xdotool = path.join(binDir, 'xdotool');
    writeFileSync(xdotool, '#!/bin/sh\nexit 0\n');
    chmodSync(xdotool, 0o755);
    const binary = makeBinary(dir);
    const jsonPath = path.join(dir, 'release-perf.json');
    const result = run(dir, [
      '--binary', binary,
      '--iterations', '2',
      '--idle-seconds', '0.05',
      '--timeout-seconds', '5',
      '--json', jsonPath,
    ], {
      DISPLAY: ':99',
      PATH: `${binDir}:${process.env.PATH}`,
    });
    assert.equal(result.status, 0, result.stderr + result.stdout);
    const report = JSON.parse(readFileSync(jsonPath, 'utf8'));
    assert.equal(report.coldStart.samples.length, 2, JSON.stringify(report.coldStart));
    assert.equal(report.coldStart.median.windowMs >= 0, true);
    assert.equal(report.coldStart.median.mainRssMb > 0, true);
    assert.equal(report.coldStart.median.treeRssMb > 0, true);
    assert.equal(report.coldStart.median.treePssMb > 0, true);
    assert.match(result.stdout, /External spawn-to-window/);
  });
});

test('parses the committed docs/eval.md artifact baseline', () => {
  withTemp((dir) => {
    const binary = makeBinary(dir, 50, null);
    const jsonPath = path.join(dir, 'release-perf.json');
    const result = run(dir, [
      '--binary', binary,
      '--baseline', path.join(repoRoot, 'docs/eval.md'),
      '--iterations', '1',
      '--idle-seconds', '0',
      '--json', jsonPath,
    ]);
    assert.equal(result.status, 0, result.stderr + result.stdout);
    const report = JSON.parse(readFileSync(jsonPath, 'utf8'));
    assert.equal(report.artifact.baselineBytes, 22802136);
  });
});

test('reports not measured but exits 0 when headless launch iterations fail', () => {
  withTemp((dir) => {
    const binDir = path.join(dir, 'bin');
    mkdirSync(binDir);
    const xdotool = path.join(binDir, 'xdotool');
    writeFileSync(xdotool, '#!/bin/sh\nif [ "$1" = "version" ]; then exit 0; fi\nexit 1\n');
    chmodSync(xdotool, 0o755);
    const binary = makeBinary(dir);
    const jsonPath = path.join(dir, 'release-perf.json');
    const result = run(dir, [
      '--binary', binary,
      '--iterations', '1',
      '--idle-seconds', '0',
      '--timeout-seconds', '1',
      '--json', jsonPath,
    ], { DISPLAY: ':99', PATH: `${binDir}:${process.env.PATH}` });
    assert.equal(result.status, 0, result.stderr + result.stdout);
    assert.match(result.stdout, /not measured/i);
    const report = JSON.parse(readFileSync(jsonPath, 'utf8'));
    assert.equal(report.coldStart.samples.length, 0);
    assert.match(report.coldStart.reason, /xdotool/i);
  });
});
