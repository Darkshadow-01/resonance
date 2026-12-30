#!/usr/bin/env node
// Gate deterministic Rust core evals against the reference baseline in docs/eval.md.
// Thresholds mirror docs/eval.md ("Fine-grained regression thresholds from the
// old runner"): all metrics are lower-is-better. A real improvement updates the
// baseline in docs/eval.md in the same commit; never silently re-baseline.
import { readFileSync } from 'node:fs';

// Fractional regression allowance over the reference baseline.
const DEFAULT_THRESHOLD = 0.25;
const THRESHOLDS = {
  'library.seed_50k_ms': 0.4,
  'library.db_bytes': 0.05,
  'audio.stream_start_ms': 1.0,
  'audio.eq_cpu_pct': 0.5,
};

function parseArgs(argv) {
  const args = { baseline: 'docs/eval.md', input: null };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '--baseline' || arg === '--input') {
      const value = argv[i + 1];
      if (!value) throw new Error(`${arg} requires a path`);
      args[arg.slice(2)] = value;
      i += 1;
    } else {
      throw new Error(`unknown argument: ${arg}`);
    }
  }
  return args;
}

function splitRow(line) {
  const cells = line.trim().split('|').map((cell) => cell.trim());
  if (cells[0] === '') cells.shift();
  if (cells[cells.length - 1] === '') cells.pop();
  return cells;
}

function parseBaseline(markdown) {
  const lines = markdown.split(/\r?\n/);
  let baseline = null;
  for (let i = 0; i < lines.length; i += 1) {
    if (!lines[i].trim().startsWith('|')) continue;
    const header = splitRow(lines[i]).map((cell) => cell.replace(/`/g, ''));
    if (header[0] !== 'metric') continue;
    const baselineCol = header.findIndex((cell) => /^reference baseline\b/i.test(cell));
    if (baselineCol < 0) {
      throw new Error('baseline table has no "reference baseline" column');
    }
    baseline = new Map();
    for (let j = i + 1; j < lines.length && lines[j].trim().startsWith('|'); j += 1) {
      const raw = lines[j].trim();
      if (/^\|[\s:|-]+\|$/.test(raw)) continue;
      const cells = splitRow(raw);
      if (cells.length <= baselineCol) continue;
      const metric = cells[0].replace(/`/g, '');
      const unit = cells[1]?.replace(/`/g, '') ?? '';
      const value = Number(cells[baselineCol].replace(/,/g, ''));
      if (!metric || !Number.isFinite(value) || value <= 0) {
        throw new Error(`invalid baseline row: ${raw}`);
      }
      if (baseline.has(metric)) {
        throw new Error(`duplicate baseline metric: ${metric}`);
      }
      baseline.set(metric, { unit, value });
    }
    break;
  }
  if (!baseline || baseline.size === 0) {
    throw new Error('no reference baseline table found in docs/eval.md');
  }
  return baseline;
}

function parseEvalOutput(text) {
  const metrics = new Map();
  const lines = text.split(/\r?\n/);
  for (const rawLine of lines) {
    const line = rawLine.trim();
    if (!line.startsWith('EVAL')) continue;
    const match = /^EVAL\s+(.*)$/.exec(line);
    if (!match) throw new Error(`malformed EVAL line: ${line}`);
    let payload;
    try {
      payload = JSON.parse(match[1]);
    } catch (error) {
      throw new Error(`invalid EVAL JSON (${error.message}): ${line}`);
    }
    if (!payload || typeof payload.metric !== 'string' || !payload.metric) {
      throw new Error(`EVAL line has no metric name: ${line}`);
    }
    if (typeof payload.unit !== 'string' || !Number.isFinite(payload.value)) {
      throw new Error(`EVAL line has invalid unit/value: ${line}`);
    }
    if (metrics.has(payload.metric)) {
      throw new Error(`duplicate EVAL metric: ${payload.metric}`);
    }
    metrics.set(payload.metric, { unit: payload.unit, value: payload.value });
  }
  return metrics;
}

function formatNumber(value) {
  if (Number.isInteger(value)) return String(value);
  return String(Number(value.toPrecision(8)));
}

function formatThreshold(threshold) {
  return `${Math.round(threshold * 100)}%`;
}

function main() {
  let args;
  try {
    args = parseArgs(process.argv.slice(2));
  } catch (error) {
    console.error(`error: ${error.message}`);
    process.exit(1);
  }

  const baseline = parseBaseline(readFileSync(args.baseline, 'utf8'));
  const input = args.input ? readFileSync(args.input, 'utf8') : readFileSync(0, 'utf8');
  const measured = parseEvalOutput(input);

  const failures = [];
  const rows = [];
  for (const [metric, base] of baseline) {
    const actual = measured.get(metric);
    if (!actual) {
      failures.push(`missing EVAL metric: ${metric}`);
      continue;
    }
    if (actual.unit !== base.unit) {
      failures.push(
        `unit mismatch for ${metric}: expected ${base.unit}, got ${actual.unit}`,
      );
      continue;
    }
    const threshold = THRESHOLDS[metric] ?? DEFAULT_THRESHOLD;
    const max = base.value * (1 + threshold);
    const regressed = actual.value > max;
    if (regressed) {
      const deltaPct = ((actual.value - base.value) / base.value) * 100;
      failures.push(
        `REGRESSION ${metric}: ${formatNumber(actual.value)} ${base.unit} > ` +
          `${formatNumber(max)} ${base.unit} (baseline ${formatNumber(base.value)}, ` +
          `+${deltaPct.toFixed(1)}%, threshold ${formatThreshold(threshold)})`,
      );
    }
    rows.push({
      metric,
      actual: formatNumber(actual.value),
      unit: base.unit,
      baseline: formatNumber(base.value),
      max: formatNumber(max),
      threshold: formatThreshold(threshold),
      status: regressed ? 'REGRESSION' : 'PASS',
    });
  }

  for (const metric of measured.keys()) {
    if (!baseline.has(metric)) {
      failures.push(`EVAL metric has no documented baseline in ${args.baseline}: ${metric}`);
    }
  }

  const out = [
    '## Deterministic Rust core perf',
    '',
    `Baseline: \`${args.baseline}\` (reference baseline table)`,
    '',
    '| Metric | Value | Unit | Baseline | Max (+threshold) | Status |',
    '| --- | ---: | --- | ---: | ---: | --- |',
    ...rows.map(
      (row) =>
        `| \`${row.metric}\` | ${row.actual} | ${row.unit} | ${row.baseline} | ` +
        `${row.max} (${row.threshold}) | ${row.status} |`,
    ),
    '',
  ].join('\n');
  process.stdout.write(`${out}\n`);

  if (failures.length > 0) {
    for (const failure of failures) console.error(failure);
    process.exit(1);
  }
}

try {
  main();
} catch (error) {
  console.error(`error: ${error.message}`);
  process.exit(1);
}
