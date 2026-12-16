#!/usr/bin/env node
// `npm audit --audit-level=high` cannot say "this advisory is unreachable
// here". The four below are SvelteKit server-side issues — enhanced form
// actions, remote functions, and prerendered cache-control headers. Resonance
// ships through adapter-static with no server, so those code paths do not
// exist in the product. Any other high/critical advisory, including any new
// one in SvelteKit, still fails the gate.
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';

const ALLOWED = new Set([
  'GHSA-pfhg-q3qv-9q6r', // enhanced form submission redirect
  'GHSA-27mw-82g8-phjj', // prerendered cache-control XSS
  'GHSA-3r8g-jcqq-3p5j', // remote-function form parsing DoS
  'GHSA-6cf5-gc4q-fm3x', // remote-function query.batch collision
]);

function loadReport() {
  const at = process.argv.indexOf('--report');
  if (at !== -1 && process.argv[at + 1]) {
    return JSON.parse(readFileSync(process.argv[at + 1], 'utf8'));
  }
  try {
    // npm audit exits 1 when it finds anything; the report is still on stdout.
    return JSON.parse(
      execFileSync('npm', ['audit', '--json'], {
        encoding: 'utf8',
        stdio: ['ignore', 'pipe', 'ignore'],
      }),
    );
  } catch (error) {
    if (!error.stdout) throw error;
    return JSON.parse(error.stdout);
  }
}

function evaluate(report) {
  const seen = new Set();
  const unlabelled = [];
  for (const [name, vuln] of Object.entries(report.vulnerabilities ?? {})) {
    if (vuln.severity !== 'high' && vuln.severity !== 'critical') continue;
    const ids = (vuln.via ?? [])
      .filter((via) => typeof via === 'object' && via.url)
      .map((via) => /GHSA-[a-z0-9-]+/i.exec(via.url)?.[0])
      .filter(Boolean);
    for (const id of ids) seen.add(id);
    if (ids.length === 0) unlabelled.push(`${name} (${vuln.severity})`);
  }
  return { seen: [...seen], unlabelled };
}

const { seen, unlabelled } = evaluate(loadReport());
const unknown = seen.filter((id) => !ALLOWED.has(id));

if (unknown.length || unlabelled.length) {
  if (unknown.length) console.error(`unallowlisted advisories: ${unknown.join(', ')}`);
  if (unlabelled.length)
    console.error(`high/critical findings without a GHSA id: ${unlabelled.join(', ')}`);
  process.exit(1);
}

console.log(
  seen.length
    ? `npm audit gate: ${seen.length} server-only SvelteKit advisories ignored (static SPA)`
    : 'npm audit gate: clean',
);
