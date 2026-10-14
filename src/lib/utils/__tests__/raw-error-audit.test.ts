import { describe, it, expect } from 'vitest';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';

/**
 * Ticket 05 — repo-wide grep audit, run as a test so CI fails when a new
 * surface starts rendering backend-shaped error text without going through
 * `sanitizeErrorMessage` (the choke point documented in `redact.ts`).
 *
 * ESLint's `no-raw-error-text` rule already guards the *JS* sinks (console.*,
 * toast `message`/`title`) for caught errors. This file closes the gap that
 * rule cannot see: Svelte template interpolation, plus a belt-and-braces
 * pass over every `showToast` call site.
 *
 * The rules are deliberately file-scoped heuristics (grep-shaped, not
 * scope-aware): a false positive means adding a justified allowlist entry,
 * a false negative is covered by the per-surface render tests.
 */

const ROOT = process.cwd();

function walk(dir: string, match: (file: string) => boolean): string[] {
  const out: string[] = [];
  for (const entry of readdirSync(dir)) {
    const full = join(dir, entry);
    if (statSync(full).isDirectory()) out.push(...walk(full, match));
    else if (match(full)) out.push(full);
  }
  return out;
}

const rel = (file: string): string => relative(ROOT, file).replaceAll('\\', '/');

const sourceFiles = walk(join(ROOT, 'src'), (f) => /\.(svelte|ts)$/.test(f));
const svelteFiles = sourceFiles.filter((f) => f.endsWith('.svelte'));

/** Comments hide doc examples; `<script>`/`<style>` hide non-render logic. */
const withoutComments = (src: string): string => src.replace(/\/\*[\s\S]*?\*\//g, '');
const templateOf = (src: string): string =>
  withoutComments(src)
    .replace(/<script[\s\S]*?<\/script>/g, '')
    .replace(/<style[\s\S]*?<\/style>/g, '');

/**
 * Allowlist — entries must name why the raw interpolation there is safe.
 * Additions need the same justification a reviewer would ask for in a PR.
 */
const TEMPLATE_ALLOWLIST = new Map([
  [
    'src/lib/components/Controls/FilterControl.svelte',
    'renders its `error` prop; the only caller (+page.svelte genre filter) never passes one, ' +
      'and no caller feeds it backend-shaped text — guarded by the toast/service audits below',
  ],
]);

describe('audit: no raw backend error interpolation in templates', () => {
  it('every template mentioning an error-bearing token routes it through sanitizeErrorMessage', () => {
    const offenders: string[] = [];

    for (const file of svelteFiles) {
      const src = readFileSync(file, 'utf8');
      const template = templateOf(src);
      const hits = template.match(/\{[#/:]?[^{}]*\b(?:error|Error|errs?)\b[^{}]*\}/g) ?? [];
      if (hits.length === 0) continue;

      const path = rel(file);
      if (src.includes('sanitizeErrorMessage') || TEMPLATE_ALLOWLIST.has(path)) continue;
      offenders.push(`${path}: ${hits.join(' | ')}`);
    }

    expect(offenders).toEqual([]);
  });

  it('syncProgress.error / syncError are only rendered by a sanitizing component', () => {
    const offenders: string[] = [];

    for (const file of svelteFiles) {
      const src = readFileSync(file, 'utf8');
      const template = templateOf(src);
      const touchesSyncError =
        template.includes('syncProgress.error') || /\{\s*syncError[\s?}]/.test(template);
      if (!touchesSyncError) continue;
      if (!src.includes('sanitizeErrorMessage')) offenders.push(rel(file));
    }

    expect(offenders).toEqual([]);
  });

  it('every `{…}.message` template interpolation lives in a sanitizing file', () => {
    const offenders: string[] = [];

    for (const file of svelteFiles) {
      const src = readFileSync(file, 'utf8');
      const template = templateOf(src);
      const hits = template.match(/\{[^{}]*\.message[^{}]*\}/g) ?? [];
      if (hits.length === 0) continue;

      const path = rel(file);
      if (src.includes('sanitizeErrorMessage')) continue;
      // Toast sink: every showToast call site is audited by the rule below.
      if (path === 'src/lib/components/Common/ToastContainer.svelte') continue;
      offenders.push(`${path}: ${hits.join(' | ')}`);
    }

    expect(offenders).toEqual([]);
  });
});

describe('audit: toast call sites never pass unsanitized dynamic messages', () => {
  /**
   * The sink itself (`toast.svelte.ts`) only receives strings — call sites
   * are the boundary. A file with a non-literal `message:` reaching
   * `showToast` must use `sanitizeErrorMessage` somewhere; files whose
   * messages are all fixed literals need nothing (they cannot leak).
   */
  it('dynamic toast messages come from files that sanitize', () => {
    const offenders: string[] = [];

    for (const file of sourceFiles) {
      const src = readFileSync(file, 'utf8');
      if (!src.includes('showToast(')) continue;
      // The sink: destructure parameters, not message payloads.
      if (rel(file) === 'src/lib/stores/toast.svelte.ts') continue;

      const messages = [...src.matchAll(/message:\s*([^\n]+)/g)].map((m) => m[1]);
      const hasDynamic = messages.some((value) => !/^\s*['"`]/.test(value));
      if (hasDynamic && !src.includes('sanitizeErrorMessage')) {
        offenders.push(rel(file));
      }
    }

    expect(offenders).toEqual([]);
  });
});
