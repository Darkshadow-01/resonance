import { describe, it, expect } from 'vitest';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';

/**
 * Ticket 27 — design-system enforcement, run as a test so CI fails when a new
 * surface reintroduces what the audit removed.
 *
 * ESLint already guards two of these per-edit (`design/no-raw-hex`,
 * `design/no-transition-all` — see eslint.config.js); this file closes the
 * gaps a per-file lint rule cannot see: repo-wide token resolution, the
 * single-definition guarantees (spinner / focus halo / button variants), and
 * the motion + type scales. Ticket rule "no raw error text" is covered by
 * raw-error-audit.test.ts.
 *
 * Every allowlist entry must name why the exception is safe. The "before"
 * numbers (434 inline styles, 90 raw px tokens) are the pre-ticket audit
 * baseline — the report in the ticket compares against them.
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

const allFiles = walk(join(ROOT, 'src'), () => true);
const svelteFiles = allFiles.filter((f) => f.endsWith('.svelte'));
const cssFiles = allFiles.filter((f) => f.endsWith('.css'));
const read = (f: string): string => readFileSync(f, 'utf8');

/** Blank comments (same length) so prose may name a hex / quote a class. */
const blankComments = (src: string): string =>
  src
    .replace(/\/\*[\s\S]*?\*\/|<!--[\s\S]*?-->/g, (m) => m.replace(/[^\n]/g, ' '))
    .replace(/([^:]|^)\/\/[^\n]*/g, (m) => m.replace(/[^\n]/g, ' '));

const appCss = () => read(join(ROOT, 'src/app.css'));
const tokensCss = () => read(join(ROOT, 'src/design-tokens.css'));

// ---------------------------------------------------------------------------
// Colour + inline-style rules (mirror and extend the ESLint design/* rules)
// ---------------------------------------------------------------------------

describe('T27: components carry no raw hex', () => {
  it('no #hex literal survives in any .svelte file (comments exempt)', () => {
    const offenders: string[] = [];
    for (const file of svelteFiles) {
      const hits = blankComments(read(file)).match(/#[\da-fA-F]{3,8}\b/g);
      if (hits) offenders.push(`${rel(file)}: ${[...new Set(hits)].join(', ')}`);
    }
    expect(offenders).toEqual([]);
  });
});

describe('T27: no raw px in inline styles', () => {
  it('static style="…" attributes contain no px lengths', () => {
    const offenders: string[] = [];
    for (const file of svelteFiles) {
      const src = read(file);
      for (const m of src.matchAll(/style="[^"]*"/g)) {
        const px = m[0].match(/(?<![\w.-])(\d+(?:\.\d+)?)px/g);
        if (px) offenders.push(`${rel(file)}: ${px.join(' ')} — ${m[0].slice(0, 90)}`);
      }
    }
    expect(offenders).toEqual([]);
  });

  it('style={…} expressions contain no px lengths (allowlisted dynamic geometry only)', () => {
    /**
     * VirtualList: the `gap` prop is a number handed to it by callers — the
     * margin must scale with the prop, so it cannot be a token or a class.
     */
    const ALLOWLIST = new Map([
      [
        'src/lib/components/Common/VirtualList.svelte',
        'margin-bottom derives from the numeric `gap` prop (component API, caller-supplied)',
      ],
    ]);
    const offenders: string[] = [];
    for (const file of svelteFiles) {
      const path = rel(file);
      if (ALLOWLIST.has(path)) continue;
      const src = read(file);
      for (const m of src.matchAll(/style=\{[^>]*?\}/g)) {
        const px = m[0].match(/(?<![\w.-])(\d+(?:\.\d+)?)px/g);
        if (px) offenders.push(`${path}: ${px.join(' ')} — ${m[0].slice(0, 90)}`);
      }
    }
    expect(offenders).toEqual([]);
  });

  it('the pre-ticket inline-style count (434) stays beaten', () => {
    const count = svelteFiles.reduce((n, f) => n + (read(f).match(/style="/g)?.length ?? 0), 0);
    expect(count).toBeLessThan(434);
  });
});

// ---------------------------------------------------------------------------
// Token resolution: nothing references a token that does not exist
// ---------------------------------------------------------------------------

describe('T27: CSS variable resolution', () => {
  it('every var(--…) reference resolves to a defined token', () => {
    const defs = new Set<string>();
    for (const file of [...cssFiles, ...svelteFiles]) {
      const src = read(file);
      for (const m of src.matchAll(/^\s*(--[\w\\.-]+)\s*:/gm)) defs.add(m[1]);
      // Custom properties set inline on an element (style="--vol: …") and
      // read from that element's scoped CSS are valid definitions too.
      for (const m of src.matchAll(/style=["{][^"}`]*["}`]/g)) {
        for (const d of m[0].matchAll(/(--[\w.-]+)\s*:/g)) defs.add(d[1]);
      }
    }
    const offenders: string[] = [];
    for (const file of [...cssFiles, ...svelteFiles]) {
      const src = blankComments(read(file));
      for (const m of src.matchAll(/var\(\s*(--[\w.-]+)/g)) {
        const name = m[1];
        if (name.startsWith('--tw-')) continue; // Tailwind runtime internals
        if (!defs.has(name)) offenders.push(`${rel(file)}: var(${name})`);
      }
    }
    expect(offenders).toEqual([]);
  });

  it('no orphan tokens: every defined token is consumed somewhere', () => {
    // Consumed = var() reference, or a Tailwind utility/namespace that
    // resolves the token at build time (text-*, rounded-*, duration-*, …).
    const defs = new Map<string, string>();
    for (const file of ['src/design-tokens.css', 'src/app.css']) {
      const src = read(join(ROOT, file));
      for (const m of src.matchAll(/^\s*(--[\w\\.-]+)\s*:/gm))
        if (!defs.has(m[1])) defs.set(m[1], file);
    }
    const src = allFiles
      .filter((f) => /\.(svelte|css|ts)$/.test(f))
      .map(read)
      .join('\n');
    const util: Record<string, RegExp> = {
      text: /\btext-(2xs|xs|sm|base|lg|xl)\b/,
      radius: /\brounded-(none|sm|md|lg|xl|2xl|3xl|full)\b/,
      shadow: /\bshadow-(sm|md|lg|xl|2xl)\b/,
      leading: /\bleading-(none|tight|snug|normal|relaxed|loose)\b/,
      tracking: /\btracking-(tighter|tight|normal|wide|wider|widest)\b/,
      ease: /\bease-(in|out|in-out|linear|spring|soft|strong|expo-out)\b/,
    };
    const orphans: string[] = [];
    for (const name of defs.keys()) {
      const base = name.slice(2);
      if (new RegExp(`var\\(\\s*${name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}[\\s,)]`).test(src))
        continue;
      let used = false;
      for (const [ns, pattern] of Object.entries(util)) {
        if (base.startsWith(`${ns}-`) && pattern.test(src)) used = true;
      }
      if (base.startsWith('font-') && new RegExp(`\\bfont-${base.slice(5)}\\b`).test(src))
        used = true;
      // Build-time theme namespaces: prefix, then the utility suffix that reads it.
      if (base.startsWith('default-') || base.startsWith('breakpoint-')) used = true;
      if (base.startsWith('transition-duration-')) {
        const step = base.slice('transition-duration-'.length);
        if (new RegExp(`\\bduration-${step}\\b`).test(src)) used = true;
      }
      if (base.startsWith('color-')) {
        const key = base.slice(6);
        if (
          new RegExp(
            `(?:text|bg|border|fill|stroke|ring|outline|from|via|to|decoration|divide|accent|caret|shadow)-${key}\\b`,
          ).test(src)
        ) {
          used = true;
        }
      }
      if (!used) orphans.push(`${name} (${defs.get(name)})`);
    }
    expect(orphans).toEqual([]);
  });
});

// ---------------------------------------------------------------------------
// Type scale
// ---------------------------------------------------------------------------

describe('T27: one type scale', () => {
  it('no font-size literal off the scale (rem/px); var/clamp/min are the scale', () => {
    const offenders: string[] = [];
    for (const file of [...allFiles.filter((f) => /\.(svelte|css)$/.test(f))]) {
      const src = blankComments(read(file));
      for (const m of src.matchAll(/font-size:\s*([^;}\n"]+)/g)) {
        const value = m[1].trim();
        if (/^\d+(\.\d+)?(rem|px)$/.test(value)) offenders.push(`${rel(file)}: ${value}`);
      }
      for (const m of src.matchAll(/\btext-\[(?:length:)?(\d+)px\]/g)) {
        offenders.push(`${rel(file)}: class text-[${m[1]}px]`);
      }
    }
    expect(offenders).toEqual([]);
  });
});

// ---------------------------------------------------------------------------
// Single-definition guarantees: one spinner, one focus ring, one button system
// ---------------------------------------------------------------------------

describe('T27: single definitions', () => {
  it('one spinner, one inverse variant', () => {
    const css = appCss();
    expect(css.match(/\.spinner\s*\{/g)?.length).toBe(1);
    expect(css.match(/\.spinner-inverse\s*\{/g)?.length).toBe(1);
  });

  it('one focus-halo class; the dead input[style] bridge stays gone', () => {
    const css = blankComments(appCss());
    expect(css.match(/\.focus-halo:focus-visible\s*\{/g)?.length).toBe(1);
    expect(css).not.toContain('button[style*=');
    expect(css).not.toMatch(/box-shadow:\s*0 0 0 3px rgba\(/);
  });

  it('each button variant is defined exactly once', () => {
    const css = appCss();
    for (const v of ['btn-primary', 'btn-secondary', 'btn-ghost', 'btn-danger', 'btn-warning']) {
      expect(css.match(new RegExp(`\\.${v}\\s*\\{`, 'g'))?.length ?? 0).toBe(1);
    }
  });
});

// ---------------------------------------------------------------------------
// Motion scale
// ---------------------------------------------------------------------------

describe('T27: one motion scale', () => {
  it('the theme owns the three durations; the spring alias is gone', () => {
    const tokens = tokensCss();
    expect(tokens).toMatch(/--transition-duration-fast:\s*140ms/);
    expect(tokens).toMatch(/--transition-duration-base:\s*180ms/);
    expect(tokens).toMatch(/--transition-duration-slow:\s*260ms/);
    expect(tokens).not.toContain('--transition-spring');
  });

  it('components use duration-fast|base|slow — never duration-<number>', () => {
    const offenders: string[] = [];
    for (const file of svelteFiles) {
      const hits = read(file).match(/\bduration-\d+\b/g);
      if (hits) offenders.push(`${rel(file)}: ${[...new Set(hits)].join(', ')}`);
    }
    expect(offenders).toEqual([]);
  });

  it('raw milliseconds appear only in animation/keyframe declarations', () => {
    const offenders: string[] = [];
    for (const file of svelteFiles) {
      const stripped = blankComments(read(file))
        .replace(/animation(?:-delay|-duration)?\s*:[^;}\n]+;?/g, '')
        .replace(/@keyframes[\s\S]*?\n\}/g, '');
      const hits = stripped.match(/\b\d+(\.\d+)?ms\b/g);
      if (hits) offenders.push(`${rel(file)}: ${[...new Set(hits)].join(', ')}`);
    }
    expect(offenders).toEqual([]);
  });

  it('no transition-all anywhere in components', () => {
    const offenders = svelteFiles.filter((f) => /\btransition-all\b/.test(blankComments(read(f))));
    expect(offenders.map(rel)).toEqual([]);
  });
});

// ---------------------------------------------------------------------------
// ADR-0008 — one home for the glass material
// ---------------------------------------------------------------------------

/**
 * An allow-list is only as strong as the thing that enforces it. Three checks,
 * each closing a different hole: the blur can only be *declared* in one file
 * (otherwise a component can re-invent the envelope), every declaration in that
 * file must belong to a named material (so nothing sneaks in as a bare
 * `backdrop-filter`), and only the allow-listed surfaces may consume it — so
 * putting glass on a card fails a test rather than quietly shipping.
 */
describe('T28: glass is an overlay material, not a surface colour', () => {
  const nonTestFiles = allFiles.filter(
    (f) => !f.includes('/__tests__/') && /\.(svelte|css|ts)$/.test(f),
  );

  /** The selector text of the rule that encloses `index` in `css`. */
  function selectorFor(css: string, index: number): string {
    const open = css.lastIndexOf('{', index);
    const before = Math.max(css.lastIndexOf('}', open), css.lastIndexOf('{', open - 1));
    return css.slice(before + 1, open).trim();
  }

  it('declares backdrop-filter in exactly one file', () => {
    const offenders = nonTestFiles
      .filter((f) => /backdrop-filter/.test(blankComments(read(f))))
      .map(rel)
      .filter((f) => f !== 'src/app.css');
    expect(offenders).toEqual([]);
  });

  it('every blur in app.css belongs to a named material', () => {
    const css = blankComments(appCss());
    const offenders: string[] = [];
    for (const match of css.matchAll(/-?backdrop-filter\s*:/g)) {
      const selector = selectorFor(css, match.index ?? 0);
      if (selector.startsWith('@')) continue; // the feature query itself
      if (!/\.(?:glass|scrim)\b/.test(selector)) offenders.push(selector);
    }
    expect(offenders).toEqual([]);
  });

  it('only allow-listed surfaces consume the material', () => {
    // A third surface has to edit this list — and therefore ADR-0008 — to pass.
    const consumers = svelteFiles
      .filter((f) => /\bclass="[^"]*\b(?:glass|scrim)\b/.test(blankComments(read(f))))
      .map(rel)
      .sort();
    expect(consumers).toEqual([
      'src/lib/components/CommandPalette/ShortcutHelp.svelte',
      'src/lib/components/Player/FullPlayer.svelte',
      'src/lib/components/Player/NowPlaying.svelte',
    ]);
  });
});
