import { describe, expect, it } from 'vitest';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { WHITE, compositeOver, hexChannels, luminanceRGB, ratioL, type Rgb } from '../contrast';

/**
 * ADR-0008 / slice 18e — the full-screen player's *ambient backdrop*.
 *
 * This file exists because of what `glass-contrast.test.ts` **measured**: no
 * glass fill alpha that still reads as glass can carry a secondary text colour
 * step over arbitrary artwork. The vivid artwork wash the reference players use
 * therefore cannot own text legibility. The scrims do, and this is where that
 * guarantee is pinned.
 *
 * Worst case is a **pure-white** cover, and it genuinely bounds every possible
 * cover: `.ambient-wash` ends in `brightness(45%)`, which caps *every* channel
 * at 45% of full, so white comes out brighter than any other colour can. Black
 * is not a risk — a darker backdrop only raises contrast.
 *
 * Every number here is parsed out of the shipped CSS rather than restated, so
 * lightening the wash or shortening the scrim to make a screenshot prettier has
 * to re-run these assertions instead of silently voiding them.
 */

const tokensCss = readFileSync(resolve(process.cwd(), 'src/design-tokens.css'), 'utf8');
const appCss = readFileSync(resolve(process.cwd(), 'src/app.css'), 'utf8');
const playerSrc = readFileSync(
  resolve(process.cwd(), 'src/lib/components/Player/FullPlayer.svelte'),
  'utf8',
);

/**
 * The design floor for the scrim plateau, as a percentage of the viewport
 * measured from the bottom. The title's top edge measures ~39% in the worst
 * real case — a 600px-tall window, where the content overflows and
 * `safe-center` stops centring — so 45% is a deliberate margin above it, not a
 * round number. `tests/e2e/glass-surfaces.spec.ts` asserts the same bound
 * against the *rendered* bounding box, which is what catches a layout change
 * that would push text up into the wash.
 */
const TEXT_BAND_FLOOR_PCT = 45;

/** WCAG AA for normal-size text. */
const AA = 4.5;

function token(name: string, depth = 0): string {
  const match = tokensCss.match(new RegExp(`^\\s*${name}:\\s*([^;]+);`, 'm'));
  if (!match) throw new Error(`token ${name} not found in design-tokens.css`);
  const value = match[1]!.trim();
  const alias = value.match(/^var\(\s*(--[\w-]+)\s*\)$/);
  if (alias?.[1] === undefined || depth > 5) return value;
  return token(alias[1], depth + 1);
}

/** The declaration body of a top-level rule, by literal selector. */
function cssRule(selector: string): string {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const match = appCss.match(new RegExp(`${escaped}\\s*\\{([^}]*)\\}`));
  if (!match) throw new Error(`rule ${selector} not found in app.css`);
  return match[1]!;
}

const wash = cssRule('.ambient-wash');
const scrim = cssRule('.ambient-scrim-bottom');

const brightness = Number(/brightness\(([\d.]+)%\)/.exec(wash)?.[1]) / 100;
const washAlpha = Number(/opacity:\s*([\d.]+)/.exec(wash)?.[1]);

const bg = hexChannels(token('--bg'));
const bgStops = [...scrim.matchAll(/var\(--bg\)\s+([\d.]+)%/g)].map((m) => Number(m[1]));
if (bgStops.length === 0) throw new Error('no var(--bg) stops in .ambient-scrim-bottom');
const plateauPct = Math.max(...bgStops);
const fadeEndPct = Number(/transparent\s+([\d.]+)%/.exec(scrim)?.[1]);

/**
 * The worst-case painted backdrop behind text: a pure-white cover through the
 * wash envelope, then the bottom scrim at `alpha`.
 *
 * Blur is a no-op for a uniform cover and `saturate` leaves a neutral grey
 * neutral, so the wash reduces to `brightness` — which is the point: the two
 * filters that make the wash look good cannot make it *brighter* than this.
 */
function backdropAt(scrimAlpha: number): Rgb {
  const [wr, wg, wb] = WHITE;
  const lit: Rgb = [wr * brightness, wg * brightness, wb * brightness];
  const washed = compositeOver(lit, washAlpha, bg);
  return compositeOver(bg, scrimAlpha, washed);
}

function contrastOverBackdrop(textToken: string, scrimAlpha: number): number {
  const fg = hexChannels(token(textToken));
  return ratioL(luminanceRGB(...fg), luminanceRGB(...backdropAt(scrimAlpha)));
}

/** Every text token the contrast audit already clears AA on the canvas. */
const AUDITED_TEXT_TOKENS = [
  '--text-primary',
  '--text-secondary',
  '--text-tertiary',
  '--text-muted',
] as const;

describe('slice 18e: the ambient wash is vivid on purpose', () => {
  it('reads the envelope out of the shipped CSS, not from a copy', () => {
    expect(brightness).toBeCloseTo(0.45, 5);
    expect(washAlpha).toBeCloseTo(0.7, 5);
    expect(plateauPct).toBe(50);
    expect(fadeEndPct).toBe(60);
  });

  it('is strong enough to be seen behind the glass (the reason for the slice)', () => {
    // A wash that is not visible cannot make a frosted surface read as glass —
    // this is the regression guard for the faint `opacity-25` backdrop it
    // replaced.
    expect(washAlpha).toBeGreaterThanOrEqual(0.6);
  });

  it('is darkened, so it never becomes a light surface the light text fights', () => {
    expect(brightness).toBeLessThanOrEqual(0.5);
  });

  it('leaves the hero vivid above the fade', () => {
    expect(fadeEndPct).toBeLessThanOrEqual(65);
    // ...and the fade must actually finish, or the wash is uniformly veiled.
    expect(fadeEndPct).toBeGreaterThan(plateauPct);
  });

  it('covers the whole text band with a solid --bg plateau', () => {
    expect(plateauPct).toBeGreaterThanOrEqual(TEXT_BAND_FLOOR_PCT);
  });
});

describe('slice 18e: the scrim carries text contrast, not the glass fill', () => {
  it('the plateau is the audited canvas pair, at its recorded ratio', () => {
    // At alpha 1 the scrim *is* --bg, so no text pair is re-litigated here:
    // every audited ratio is preserved rather than approximated.
    expect(backdropAt(1)).toEqual(bg);
    for (const name of AUDITED_TEXT_TOKENS) {
      expect(contrastOverBackdrop(name, 1), `${name} on the plateau`).toBeGreaterThanOrEqual(AA);
    }
  });

  it('every audited token still clears AA at the weakest guaranteed alpha', () => {
    // 0.90 is the weakest the scrim gets anywhere inside the floor: the fade
    // only begins above the plateau, and the plateau is >= the floor.
    for (const name of AUDITED_TEXT_TOKENS) {
      expect(contrastOverBackdrop(name, 0.9), `${name} at scrim 0.90`).toBeGreaterThanOrEqual(AA);
    }
  });

  it('a secondary colour step is now possible over artwork — the new capability', () => {
    // Slice 18a proved this was impossible on the glass fill alone. Moving the
    // guarantee to the scrim is what buys it back, which is the whole argument
    // for the vivid backdrop being shippable.
    expect(contrastOverBackdrop('--text-secondary', 0.9)).toBeGreaterThanOrEqual(AA);
    expect(contrastOverBackdrop('--text-muted', 0.9)).toBeGreaterThanOrEqual(AA);
  });

  it('without the scrim it fails — so the scrim is load-bearing, not decoration', () => {
    expect(contrastOverBackdrop('--text-secondary', 0)).toBeLessThan(AA);
    expect(contrastOverBackdrop('--text-muted', 0)).toBeLessThan(AA);
  });
});

describe('slice 18e: the backdrop is wired up, and bounded', () => {
  it('the player applies all three classes (the CSS cannot be dead)', () => {
    for (const cls of ['ambient-wash', 'ambient-scrim-top', 'ambient-scrim-bottom']) {
      expect(playerSrc, `FullPlayer must use .${cls}`).toContain(cls);
    }
  });

  it('the ambient tint is ellipse-bounded so it cannot reach the text band', () => {
    // The default radial size is farthest-corner, which would wash a white
    // cover over the whole viewport and re-light the backdrop the scrim is
    // protecting. Explicit radii keep the tint in the hero.
    expect(playerSrc).toMatch(/radial-gradient\(\s*[\d.]+%\s+[\d.]+%\s+at\s/);
  });
});
