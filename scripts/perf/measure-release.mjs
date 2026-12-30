#!/usr/bin/env node
// Advisory Linux release measurements: artifact size always; external
// spawn-to-window and idle process RSS/PSS when a display + xdotool exist.
// Never fails a PR on shared-runner noise — the CI job is continue-on-error and
// this script exits 0 after reporting measurement gaps.
import { spawn, spawnSync } from 'node:child_process';
import {
  chmodSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';

const TARGETS = { coldStartMs: 2000, idleRssMb: 250 };
const DEFAULT_BASELINE = 'docs/eval.md';

function parseArgs(argv) {
  const args = {
    binary: null,
    baseline: DEFAULT_BASELINE,
    iterations: 3,
    idleSeconds: 5,
    timeoutSeconds: 20,
    json: null,
  };
  const optionKeys = {
    '--binary': 'binary',
    '--baseline': 'baseline',
    '--iterations': 'iterations',
    '--idle-seconds': 'idleSeconds',
    '--timeout-seconds': 'timeoutSeconds',
    '--json': 'json',
  };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    const key = optionKeys[arg];
    if (!key) throw new Error(`unknown option: ${arg}`);
    if (key === 'binary' || key === 'baseline' || key === 'json') {
      const value = argv[i + 1];
      if (!value) throw new Error(`${arg} requires a value`);
      args[key] = value;
      i += 1;
    } else {
      const value = Number(argv[i + 1]);
      if (!Number.isFinite(value) || value < 0) {
        throw new Error(`${arg} requires a non-negative number`);
      }
      args[key] = key === 'iterations' ? Math.trunc(value) : value;
      i += 1;
    }
  }
  if (!args.binary) throw new Error('--binary <path> is required');
  if (args.iterations < 1) throw new Error('--iterations must be at least 1');
  if (args.timeoutSeconds <= 0) throw new Error('--timeout-seconds must be positive');
  return args;
}

function parseArtifactBaseline(baselinePath) {
  if (!existsSync(baselinePath)) return { bytes: null, source: baselinePath };
  const text = readFileSync(baselinePath, 'utf8');
  const match = /\bbinary\s+([\d,]+)\s+bytes\b/i.exec(text);
  return {
    bytes: match ? Number(match[1].replace(/,/g, '')) : null,
    source: baselinePath,
  };
}

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function median(values) {
  const sorted = values.filter(Number.isFinite).sort((a, b) => a - b);
  if (sorted.length === 0) return null;
  const mid = Math.floor(sorted.length / 2);
  if (sorted.length % 2 === 1) return sorted[mid];
  return (sorted[mid - 1] + sorted[mid]) / 2;
}

function round(value, places = 1) {
  if (!Number.isFinite(value)) return value;
  const factor = 10 ** places;
  return Math.round(value * factor) / factor;
}

function readVmRssMb(pid) {
  try {
    const status = readFileSync(`/proc/${pid}/status`, 'utf8');
    const match = /^VmRSS:\s+(\d+)\s+kB$/m.exec(status);
    return match ? Number(match[1]) / 1024 : null;
  } catch {
    return null;
  }
}

function readPssMb(pid) {
  try {
    const smaps = readFileSync(`/proc/${pid}/smaps_rollup`, 'utf8');
    const match = /^Pss:\s+(\d+)\s+kB$/m.exec(smaps);
    return match ? Number(match[1]) / 1024 : null;
  } catch {
    return null;
  }
}

function collectProcessTree(pid, seen = new Set()) {
  if (seen.has(pid)) return seen;
  seen.add(pid);
  try {
    const children = readFileSync(`/proc/${pid}/task/${pid}/children`, 'utf8')
      .trim()
      .split(/\s+/)
      .filter(Boolean)
      .map(Number);
    for (const childPid of children) collectProcessTree(childPid, seen);
  } catch {
    // Process exited or no children file; the pid itself is still sampled.
  }
  return seen;
}

function sampleMemory(pid) {
  const pids = collectProcessTree(pid);
  let treeRss = 0;
  let treePss = 0;
  let havePss = false;
  for (const p of pids) {
    const rss = readVmRssMb(p);
    if (rss !== null) treeRss += rss;
    const pss = readPssMb(p);
    if (pss !== null) {
      treePss += pss;
      havePss = true;
    }
  }
  return {
    mainRssMb: readVmRssMb(pid),
    treeRssMb: treeRss > 0 ? round(treeRss) : null,
    treePssMb: havePss ? round(treePss) : null,
  };
}

function stopProcessGroup(child) {
  if (!child.pid) return Promise.resolve();
  const killGroup = (signal) => {
    try {
      process.kill(-child.pid, signal);
    } catch {
      // Group already gone.
    }
  };
  return (async () => {
    if (child.exitCode === null && child.signalCode === null) {
      killGroup('SIGTERM');
      await Promise.race([
        new Promise((resolve) => child.once('exit', resolve)),
        sleep(1000),
      ]);
    }
    if (child.exitCode === null && child.signalCode === null) {
      killGroup('SIGKILL');
      await Promise.race([
        new Promise((resolve) => child.once('exit', resolve)),
        sleep(500),
      ]);
    }
    // Clean up any straggler in the process group even if the parent exited.
    killGroup('SIGKILL');
  })();
}

async function runIteration({ binary, idleMs, timeoutMs }) {
  const profile = mkdtempSync(path.join(tmpdir(), 'resonance-perf-profile-'));
  mkdirSync(path.join(profile, 'home'));
  const runtime = path.join(profile, 'runtime');
  mkdirSync(runtime, { mode: 0o700 });
  chmodSync(runtime, 0o700);

  const env = {
    ...process.env,
    HOME: path.join(profile, 'home'),
    XDG_CONFIG_HOME: path.join(profile, 'config'),
    XDG_DATA_HOME: path.join(profile, 'data'),
    XDG_CACHE_HOME: path.join(profile, 'cache'),
    XDG_RUNTIME_DIR: runtime,
    // Force background server/update checks to fail fast offline (matches baseline method).
    http_proxy: 'http://127.0.0.1:9',
    https_proxy: 'http://127.0.0.1:9',
    HTTP_PROXY: 'http://127.0.0.1:9',
    HTTPS_PROXY: 'http://127.0.0.1:9',
    ALL_PROXY: 'http://127.0.0.1:9',
    NO_PROXY: '',
    // Keep software WebKitGTK stable on headless Xvfb.
    WEBKIT_DISABLE_COMPOSITING_MODE: '1',
    WEBKIT_DISABLE_DMABUF_RENDERER: '1',
    GSETTINGS_BACKEND: 'memory',
    NO_AT_BRIDGE: '1',
  };

  let child = null;
  let stderrTail = '';
  try {
    const started = performance.now();
    child = spawn(binary, [], {
      env,
      detached: true,
      stdio: ['ignore', 'ignore', 'pipe'],
    });
    child.stderr.setEncoding('utf8');
    child.stderr.on('data', (chunk) => {
      stderrTail = (stderrTail + chunk).slice(-2000);
    });

    const xdotool = spawn(
      'xdotool',
      ['search', '--sync', '--onlyvisible', '--name', 'Resonance'],
      { env, stdio: 'ignore' },
    );

    await new Promise((resolve, reject) => {
      let settled = false;
      const finish = (error) => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        child.off('exit', onAppExit);
        child.off('error', onAppError);
        xdotool.off('exit', onXdotoolExit);
        xdotool.off('error', onXdotoolError);
        if (xdotool.exitCode === null && xdotool.signalCode === null) {
          try {
            xdotool.kill('SIGKILL');
          } catch {
            // Already gone.
          }
        }
        if (error) reject(error);
        else resolve();
      };
      const tail = () => (stderrTail.trim() ? `; stderr: ${stderrTail.trim()}` : '');
      const onAppExit = (code, signal) =>
        finish(new Error(`app exited before presenting a window (code ${code}, signal ${signal})${tail()}`));
      const onAppError = (error) => finish(new Error(`failed to spawn app: ${error.message}`));
      const onXdotoolExit = (code) => {
        if (code === 0) finish();
        else finish(new Error(`xdotool search failed with exit code ${code}${tail()}`));
      };
      const onXdotoolError = (error) =>
        finish(new Error(`failed to run xdotool: ${error.message}`));
      const timer = setTimeout(
        () => finish(new Error(`timed out after ${timeoutMs} ms waiting for window${tail()}`)),
        timeoutMs,
      );
      child.once('exit', onAppExit);
      child.once('error', onAppError);
      xdotool.once('exit', onXdotoolExit);
      xdotool.once('error', onXdotoolError);
    });

    const windowMs = round(performance.now() - started);
    await sleep(idleMs);
    if (child.exitCode !== null || child.signalCode !== null) {
      throw new Error(`app exited during idle wait${stderrTail.trim() ? `: ${stderrTail.trim()}` : ''}`);
    }
    const memory = sampleMemory(child.pid);
    return {
      windowMs,
      mainRssMb: memory.mainRssMb === null ? null : round(memory.mainRssMb),
      treeRssMb: memory.treeRssMb,
      treePssMb: memory.treePssMb,
    };
  } finally {
    if (child) await stopProcessGroup(child);
    rmSync(profile, { recursive: true, force: true });
  }
}

function fmtBytes(bytes) {
  const mib = bytes / (1024 * 1024);
  return `${bytes.toLocaleString('en-US')} bytes (${mib.toFixed(1)} MiB)`;
}

function renderMarkdown(report) {
  const lines = ['## Advisory Linux release perf', ''];
  lines.push(
    'Advisory only: shared CI runner + Xvfb noise never fails PRs. ' +
      'See `docs/eval.md` (#20 desktop baseline) and `docs/perf-ci.md` for scope and update rules.',
  );
  lines.push('');
  lines.push('| Check | Value | Baseline | Target | Delta / status |');
  lines.push('| --- | ---: | ---: | ---: | --- |');
  const { artifact } = report;
  const delta =
    artifact.deltaPct === null
      ? 'no committed baseline found'
      : `${artifact.deltaPct >= 0 ? '+' : ''}${artifact.deltaPct.toFixed(1)}% (advisory)`;
  lines.push(
    `| Release binary artifact | ${fmtBytes(artifact.bytes)} | ` +
      `${artifact.baselineBytes === null ? '—' : `${artifact.baselineBytes.toLocaleString('en-US')} bytes`} | ` +
      `— | ${delta} |`,
  );
  const cs = report.coldStart;
  if (cs.samples.length > 0) {
    const n = cs.samples.length;
    const m = cs.median;
    lines.push(
      `| External spawn-to-window (median of ${n}) | ${m.windowMs} ms | ` +
        `#20 external 686 ms | <= ${TARGETS.coldStartMs} ms | ADVISORY |`,
    );
    lines.push(
      `| Idle main-process RSS (median) | ${m.mainRssMb} MiB | #20 main 204 MiB | ` +
        `<= ${TARGETS.idleRssMb} MiB | ADVISORY |`,
    );
    lines.push(
      `| Idle process-tree RSS (sum, median) | ${m.treeRssMb} MiB | ` +
        `#20 tree 520.1 MiB | — | ADVISORY |`,
    );
    lines.push(
      `| Idle process-tree PSS (median) | ${m.treePssMb} MiB | ` +
        `#20 tree 335.9 MiB | — | ADVISORY |`,
    );
    if (cs.failures.length > 0) {
      lines.push('');
      lines.push(`${cs.failures.length} of ${report.coldStart.iterationsRequested} iterations failed; medians use successful runs only.`);
    }
    lines.push('');
    lines.push(
      'Cold-start here is **external spawn-to-window under Xvfb**, not the in-app Diagnostics ' +
        '`coldStartMs` (JS boot to interactive) recorded in `docs/eval.md`; treat it as an advisory ' +
        'trend on a different host, not a portable absolute gate.',
    );
  } else {
    lines.push('');
    lines.push(
      `Cold start / idle RAM: **not measured** — ${cs.reason}. Artifact size is still tracked.`,
    );
  }
  return `${lines.join('\n')}\n`;
}

async function main() {
  const args = parseArgs(process.argv.slice(2));
  let stats;
  try {
    stats = statSync(args.binary);
  } catch {
    throw new Error(`release binary not found: ${args.binary}`);
  }

  const baseline = parseArtifactBaseline(args.baseline);
  const artifact = {
    bytes: stats.size,
    baselineBytes: baseline.bytes,
    baselineSource: baseline.source,
    deltaPct:
      baseline.bytes && baseline.bytes > 0
        ? ((stats.size - baseline.bytes) / baseline.bytes) * 100
        : null,
  };

  let coldStart;
  let skipReason = null;
  if (!process.env.DISPLAY) {
    skipReason = 'DISPLAY not set (run under xvfb-run)';
  } else {
    const probe = spawnSync('xdotool', ['version'], { encoding: 'utf8' });
    if (probe.error && probe.error.code === 'ENOENT') {
      skipReason = 'xdotool not available on PATH';
    }
  }

  if (skipReason) {
    coldStart = {
      iterationsRequested: args.iterations,
      reason: skipReason,
      samples: [],
      failures: [],
      median: null,
    };
  } else {
    const samples = [];
    const failures = [];
    for (let i = 0; i < args.iterations; i += 1) {
      try {
        samples.push(
          await runIteration({
            binary: args.binary,
            idleMs: args.idleSeconds * 1000,
            timeoutMs: args.timeoutSeconds * 1000,
          }),
        );
      } catch (error) {
        failures.push({ iteration: i + 1, error: error.message });
      }
    }
    if (samples.length === 0) {
      coldStart = {
        iterationsRequested: args.iterations,
        reason: `all iterations failed (${failures[0]?.error ?? 'unknown error'})`,
        samples,
        failures,
        median: null,
      };
    } else {
      coldStart = {
        iterationsRequested: args.iterations,
        samples,
        failures,
        median: {
          windowMs: round(median(samples.map((s) => s.windowMs))),
          mainRssMb: round(median(samples.map((s) => s.mainRssMb))),
          treeRssMb: round(median(samples.map((s) => s.treeRssMb))),
          treePssMb: round(median(samples.map((s) => s.treePssMb))),
        },
      };
    }
  }

  const report = {
    generatedAt: new Date().toISOString(),
    binary: args.binary,
    artifact,
    coldStart,
    targets: TARGETS,
    advisory: true,
    method:
      'artifact size from stat; cold-start is external spawn-to-window under Xvfb with xdotool ' +
      '(not in-app Diagnostics coldStartMs); RSS/PSS from /proc after idle wait',
  };

  if (args.json) {
    mkdirSync(path.dirname(args.json), { recursive: true });
    writeFileSync(args.json, `${JSON.stringify(report, null, 2)}\n`);
  }
  process.stdout.write(renderMarkdown(report));
}

try {
  await main();
} catch (error) {
  console.error(`error: ${error.message}`);
  process.exit(1);
}
