import { describe, it, expect } from 'vitest';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join } from 'node:path';

/**
 * Doc-claim guards for the privacy defaults (ticket 06).
 *
 * The failure mode these catch is the one a policy audit finds a year late:
 * a document still promising behaviour the code does not implement (an
 * opt-in crash reporter that was never integrated, a "telemetry planned for
 * Phase 5" bullet, or a PRIVACY.md sentence that no longer matches the
 * defaults enforced in `prefs.ts`). Markdown is scanned rather than quoted,
 * so rewording the prose keeps the test honest — only the claim has to stay
 * true.
 */
const ROOT = process.cwd();

function read(path: string): string {
  return readFileSync(join(ROOT, path), 'utf8');
}

/** Every markdown file under docs/ plus the repo-root policy docs. */
function markdownFiles(): string[] {
  const files: string[] = [];
  const walk = (dir: string): void => {
    for (const entry of readdirSync(dir)) {
      const full = join(dir, entry);
      if (statSync(full).isDirectory()) {
        if (entry === 'node_modules' || entry.startsWith('.')) continue;
        walk(full);
      } else if (entry.endsWith('.md')) {
        files.push(full.slice(ROOT.length + 1));
      }
    }
  };
  walk(join(ROOT, 'docs'));
  for (const entry of readdirSync(ROOT)) {
    if (entry.endsWith('.md')) files.push(entry);
  }
  return files;
}

describe('documentation does not claim telemetry we do not ship', () => {
  it('has no markdown advertising a crash reporter/telemetry SDK (absence statements excepted)', () => {
    const offenders: string[] = [];
    for (const file of markdownFiles()) {
      read(file)
        .split('\n')
        .forEach((line, i) => {
          if (!/\bsentry\b/i.test(line)) return;
          // "no sentry imports", "there is no Sentry dependency" — statements
          // of absence, which is exactly what should be greppable.
          if (/no sentry|none is planned|never/i.test(line)) return;
          offenders.push(`${file}:${i + 1}: ${line.trim()}`);
        });
    }
    expect(offenders).toEqual([]);
  });

  it('the plan no longer lists telemetry/crash reporting as a future deliverable', () => {
    const plan = read('docs/implementation-plan.md');
    expect(plan).not.toMatch(/opt-in telemetry/i);
    expect(plan).not.toMatch(/telemetry\/crash reporting/i);
    // The TRD's crash-reporting entry is an explicit "none", not an option.
    expect(read('docs/TRD.md')).toMatch(/\*\*Crash Reporting:\*\*\s*None/i);
  });
});

describe('PRIVACY.md states the defaults the code enforces', () => {
  const privacy = read('PRIVACY.md');

  it('scrobbling is documented as opt-in and off by default', () => {
    expect(privacy).toMatch(/scrobbling is opt-in and off by default/i);
  });

  it('Require HTTPS is documented as on unless the user turns it off', () => {
    expect(privacy).toMatch(/Require HTTPS[\s\S]{0,400}on unless the user turns it off/i);
  });

  it('the per-server acknowledgement and its revocation are documented', () => {
    expect(privacy).toMatch(/stored per server in the OS keychain/i);
    expect(privacy).toMatch(/Revoke acknowledgment/i);
  });

  it('does not imply the local database is encrypted (plaintext-at-rest is deliberate)', () => {
    // Kept in sync with the Rust-side docs assertion in
    // src-tauri/src/commands/privacy.rs — both directions, same claim list.
    for (const claim of [
      'sqlcipher',
      'database is encrypted',
      'encrypted database',
      'encrypted at rest',
      'encrypted on disk',
    ]) {
      expect(privacy.toLowerCase()).not.toContain(claim);
    }
  });
});
