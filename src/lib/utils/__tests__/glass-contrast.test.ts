import { describe, expect, it } from 'vitest';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import {
  BLACK,
  WHITE,
  compositeOver,
  hexChannels,
  luminanceRGB,
  parseCssColor,
  ratioL,
  type Rgb,
} from '../contrast';

/**
 * ADR-0008 contract: the *shipped* glass envelope must clear WCAG AA for
 * primary text over **any** album art, and must degrade to an opaque surface
 * wherever the blur cannot be relied on.
 *
 * The worst case for a translucent overlay is a uniform backdrop, so the two
 * extremes — pure white artwork and pure black artwork — bound every possible
 * cover. These assertions read the values out of `design-tokens.css` rather
 * than restating them, so changing the alpha by one step to make something look
 * nicer cannot silently break the contrast guarantee: it re-runs this.
 *
 * Slice 18a measured the sweep (`tests/e2e/glass-probe.spec.ts`); this file is
 * where the *chosen* point is pinned.
 */

const tokensCss = readFileSync(resolve(process.cwd(), 'src/design-tokens.css'), 'utf8');
const appCss = readFileSync(resolve(process.cwd(), 'src/app.css'), 'utf8');

function token(name: string): string {
  const match = tokensCss.match(new RegExp(`^\\s*${name}:\\s*([^;]+);`, 'm'));
  if (!match) throw new Error(`token ${name} not found in design-tokens.css`);
  return match[1].trim();
}

/** Resolve `var(--…)` aliases until a literal is reached (cycle-guarded). */
function resolveToken(name: string, depth = 0): string {
  const value = token(name);
  const alias = value.match(/^var\(\s*(--[\w-]+)\s*\)$/);
  if (alias?.[1] === undefined || depth > 5) return value;
  return resolveToken(alias[1], depth + 1);
}

const fill = parseCssColor(token('--glass-bg'));
const solid = hexChannels(resolveToken('--glass-bg-solid'));
const textPrimary = hexChannels(token('--text-primary'));
const textSecondary = hexChannels(token('--text-secondary'));

/** Worst-case ratio of `fg` over the glass fill, across both extreme backdrops. */
function worstCaseOverFill(fg: Rgb): number {
  const fgL = luminanceRGB(...fg);
  return Math.min(
    ...[BLACK, WHITE].map((under) =>
      ratioL(fgL, luminanceRGB(...compositeOver(fill.rgb, fill.alpha, under))),
    ),
  );
}

describe('ADR-0008: the shipped glass envelope', () => {
  it('pins the measured numbers, not a taste', () => {
    expect(fill.alpha).toBeCloseTo(0.82, 5);
    expect(token('--glass-blur')).toBe('20px');
    expect(token('--glass-saturate')).toBe('180%');
  });

  it('uses the darker canvas step for the fill (the probe found darker wins)', () => {
    // surface-1 is the canvas step; surface-2 is a chrome step above it. In a
    // dark theme with light text the darker fill wins against both extremes.
    expect(fill.rgb).toEqual(hexChannels(token('--color-surface-1')));
    expect(fill.rgb).not.toEqual(hexChannels(token('--color-surface-2')));
  });

  it('the fallback is the same colour, opaque', () => {
    expect(solid).toEqual(hexChannels(token('--color-surface-1')));
  });

  it('clears AA for primary text over any artwork', () => {
    expect(worstCaseOverFill(textPrimary)).toBeGreaterThanOrEqual(4.5);
  });

  it('cannot carry a secondary text colour step — which is why the rule exists', () => {
    // If this ever starts passing, the canon can relax the "hierarchy on glass
    // comes from size and weight" rule. Until then, it documents the measured
    // ceiling that motivated it.
    expect(worstCaseOverFill(textSecondary)).toBeLessThan(4.5);
  });
});

describe('ADR-0008: glass is never load-bearing', () => {
  it('renders an opaque fill as the base rule', () => {
    const base = appCss.match(/\.glass,\s*\n\.glass-strong\s*\{([^}]*)\}/);
    expect(base).not.toBeNull();
    expect(base?.[1]).toContain('background: var(--glass-bg-solid)');
  });

  it('adds the blur only behind a feature query', () => {
    expect(appCss).toMatch(/@supports \(backdrop-filter: blur\(1px\)\)/);
  });

  it('opts out for the OS preference and for the setting', () => {
    expect(appCss).toMatch(/@media \(prefers-reduced-transparency: reduce\)/);
    expect(appCss).toMatch(/:root\[data-transparency=['"]reduced['"]\]/);
  });

  it('declares the prefixed property too (WebKit has historically needed it)', () => {
    expect(appCss).toContain('-webkit-backdrop-filter: blur(var(--glass-blur))');
  });
});
