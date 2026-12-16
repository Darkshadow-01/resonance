import { DESKTOP_VIEWPORT, PHONE_VIEWPORT, expect, test } from './fixtures/test';
import {
  BLACK,
  WHITE,
  compositeOver,
  hexChannels,
  luminanceRGB,
  ratio,
  ratioL,
  type Rgb,
} from '../../src/lib/utils/contrast';

/**
 * Glass probe — slice 18a. **Measure before the canon is written.**
 *
 * Slice 18 added a glass tier to a design system that forbade it (DESIGN.md v2;
 * `docs/design-references/decisions.md` row "Rejected: glassmorphism / backdrop
 * blur"). That ban was reopened, and DESIGN.md is now **v3** — §2 "Surface
 * materials" is the canon this probe calibrated. It was reopened because the
 * ban's stated reason — "no sampled site uses `backdrop-filter` in its shell" —
 * died with the reference set: MD Vinyl ships real blur (the Haze library on
 * Android, a translucent `backdrop-blur` 20–40px pill on iOS).
 *
 * Reopening it means re-answering two questions with numbers:
 *
 *   1. **Contrast.** A translucent surface sits over *arbitrary artwork*, so
 *      text contrast is a function of the fill alpha. The worst case is a
 *      uniform pure-white backdrop, then a uniform pure-black one; if both
 *      clear AA, no album art can fail. Hence the sweep is pure maths over the
 *      shipped tokens, not a screenshot review.
 *   2. **Paint cost.** `backdrop-filter` forces a compositing layer and
 *      repaints as content moves beneath it. Measured as a controlled A/B —
 *      identical content, glass bar vs solid bar, across three blur radii — so
 *      the number is a *relative* cost, which is the part that transfers.
 *
 * What this file is NOT: an assertion that glass ships. Nothing in `src/` uses
 * blur yet. Slice 18c pins the chosen envelope as a unit test; the asserts here
 * only prove the maths is the repo's audited maths.
 *
 * Engine coverage: Chromium (this project) is Blink — the same engine as the
 * Android WebView, so it is the meaningful proxy for the risky platform. The
 * desktop engine is WebKitGTK **2.54.1** on the dev box, past the version where
 * WebKit shipped unprefixed `backdrop-filter`; its paint cost is deliberately
 * left unmeasured rather than assumed (see ADR-0008).
 */

/** Fill alphas swept. Apple's dark chrome tint sits around 0.8 — the knee is near it. */
const FILL_ALPHAS = [0.55, 0.6, 0.65, 0.7, 0.72, 0.74, 0.76, 0.78, 0.8, 0.82, 0.85, 0.88, 0.9];
/** Extra darkening layered under the fill, independent of blur. */
const SCRIMS = [0, 0.1, 0.18];
/** Blur radii sampled for cost, spanning MD Vinyl's measured 20–40px. */
const BLURS = [20, 30, 40];
const SATURATE = 180;
/** WCAG AA floor for body text — the floor the repo's own contrast test holds every text step to. */
const AA_BODY = 4.5;
/** The envelope this probe is calibrating. */
const PROBE_ALPHA = 0.82;
/** Frames per paint-cost run (after one discarded warm-up). */
const FRAMES = 120;

interface PaintOpts {
  blurs: number[];
  saturate: number;
  alpha: number;
  frames: number;
}

interface PaintStats {
  p50: number;
  p95: number;
}

interface PaintResult {
  solid: PaintStats;
  glass: Array<{ blur: number; p50: number; p95: number }>;
}

/** Nearest-rank percentile of a sample. Throws rather than returning a default. */
function pct(values: number[], p: number): number {
  const sorted = [...values].sort((a, b) => a - b);
  const index = Math.min(sorted.length - 1, Math.floor(p * sorted.length));
  const value = sorted[index];
  if (value === undefined) throw new Error('pct: empty sample');
  return value;
}

/** Worst-case ratio of `text` over `fill` at `alpha` on `scrim` over a backdrop. */
function worstCase(fg: Rgb, fill: Rgb, alpha: number, scrim: number): number {
  const fgL = luminanceRGB(...fg);
  return Math.min(
    ...[BLACK, WHITE].map((under) => {
      const withScrim = compositeOver(BLACK, scrim, under);
      const surface = compositeOver(fill, alpha, withScrim);
      return ratioL(fgL, luminanceRGB(...surface));
    }),
  );
}

test.describe('glass probe (slice 18a)', () => {
  test.use({ tauriMock: { authenticated: true } });

  test('sweeps the envelope: worst-case contrast, engine support, paint cost', async ({
    page,
    captureScreenshot,
  }) => {
    // Four 120-frame paint runs of an identical 200-row scroller, plus the
    // contrast sweep and the evidence shots. That sits exactly on the suite's
    // 30s UI budget and has been observed to fail at 31s on a contended box —
    // flaky rather than slow. Marking it slow triples the budget without
    // touching what it measures; the alternative (fewer frames) would change
    // the sample the numbers come from.
    test.slow();

    await page.setViewportSize(DESKTOP_VIEWPORT);
    await page.goto('/');
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();

    // Read the tokens from the live document — not by parsing the stylesheet —
    // so the probe fails if a token stops resolving.
    const tokens = await page.evaluate(() => {
      const cs = getComputedStyle(document.documentElement);
      const get = (name: string) => cs.getPropertyValue(name).trim();
      return {
        s0: get('--color-surface-0'),
        s1: get('--color-surface-1'),
        s2: get('--color-surface-2'),
        s3: get('--color-surface-3'),
        textPrimary: get('--text-primary'),
        textSecondary: get('--text-secondary'),
      };
    });

    // --- self-check: the extracted maths still reproduces the repo's audited pair
    expect(
      ratio(tokens.textSecondary, tokens.s1),
      'text-secondary on surface-1 (asserted in contrast.test.ts)',
    ).toBeGreaterThanOrEqual(AA_BODY);
    expect(ratio(tokens.textPrimary, tokens.s0)).toBeGreaterThanOrEqual(AA_BODY);

    const primary = hexChannels(tokens.textPrimary);
    const secondary = hexChannels(tokens.textSecondary);

    // --- 1. contrast sweep --------------------------------------------------
    const lines: string[] = [];
    lines.push('');
    lines.push(
      'GLASS PROBE — worst-case contrast over album art (both a pure-white and a pure-black backdrop)',
    );
    lines.push(`  text-primary ${tokens.textPrimary}   text-secondary ${tokens.textSecondary}`);
    lines.push('');
    lines.push('  fill = surface-2 (a chrome step)          fill = surface-1 (the canvas step)');
    for (const scrim of SCRIMS) {
      lines.push(`  scrim ${scrim.toFixed(2)}:`);
      lines.push('    alpha   prim(s2)  sec(s2)    prim(s1)  sec(s1)   prim ok?');
      for (const alpha of FILL_ALPHAS) {
        const p2 = worstCase(primary, hexChannels(tokens.s2), alpha, scrim);
        const q2 = worstCase(secondary, hexChannels(tokens.s2), alpha, scrim);
        const p1 = worstCase(primary, hexChannels(tokens.s1), alpha, scrim);
        const q1 = worstCase(secondary, hexChannels(tokens.s1), alpha, scrim);
        lines.push(
          `    ${alpha.toFixed(2)}    ${p2.toFixed(2).padStart(7)}  ${q2.toFixed(2).padStart(7)}` +
            `    ${p1.toFixed(2).padStart(7)}  ${q1.toFixed(2).padStart(7)}   ${p1 >= AA_BODY ? 'yes' : 'NO'}`,
        );
      }
    }

    // The binding finding is NOT the fill alpha for primary text — it is that a
    // text *colour step* cannot survive an arbitrary backdrop at all.
    lines.push('');
    for (const scrim of SCRIMS) {
      const minPrimary = FILL_ALPHAS.find(
        (a) => worstCase(primary, hexChannels(tokens.s1), a, scrim) >= AA_BODY,
      );
      lines.push(
        `  min alpha on surface-1 for text-PRIMARY >= ${AA_BODY} at scrim ${scrim.toFixed(2)}: ` +
          `${minPrimary === undefined ? 'none in range' : minPrimary.toFixed(2)}`,
      );
    }
    const strongestAlpha = Math.max(...FILL_ALPHAS);
    const strongestScrim = Math.max(...SCRIMS);
    const secondaryCeiling = worstCase(
      secondary,
      hexChannels(tokens.s1),
      strongestAlpha,
      strongestScrim,
    );
    lines.push(
      `  text-SECONDARY ceiling at the strongest swept surface (alpha ${strongestAlpha}, ` +
        `scrim ${strongestScrim}): ${secondaryCeiling.toFixed(2)} — ` +
        (secondaryCeiling >= AA_BODY
          ? 'clears body AA only at an effectively opaque fill'
          : `cannot reach body AA ${AA_BODY} anywhere in the sweep`),
    );
    lines.push(
      `  reference: Apple dark chrome tint rgba(22,22,23,.8); our surface-0 is ${tokens.s0}, surface-1 ${tokens.s1}`,
    );

    // --- 2. engine support --------------------------------------------------
    const support = await page.evaluate(() => {
      const probe = document.createElement('div');
      probe.style.backdropFilter = 'blur(20px) saturate(180%)';
      // Must be in the document: `getComputedStyle` on a detached element
      // returns empty strings, which reads as "unsupported" when it only means
      // "not rendered".
      document.body.appendChild(probe);
      const resolved = getComputedStyle(probe).backdropFilter;
      probe.remove();
      return {
        unprefixed: CSS.supports('backdrop-filter', 'blur(20px)'),
        prefixed: CSS.supports('-webkit-backdrop-filter', 'blur(20px)'),
        resolvesTo: resolved,
      };
    });
    lines.push('');
    lines.push(`ENGINE — CSS.supports('backdrop-filter'): ${support.unprefixed}`);
    lines.push(`         CSS.supports('-webkit-backdrop-filter'): ${support.prefixed}`);
    lines.push(`         resolved value on a rendered element: ${support.resolvesTo || '(none)'}`);

    // --- 3. paint cost: identical content, glass bar vs solid bar -----------
    // The seeded fixture library is far too small to scroll, so the probe builds
    // its own controlled scroller. Same rows every run; only the bar changes.
    // Absolute numbers are headless Chromium; the *delta* is the transferable part.
    const paint = await page.evaluate(
      async (opts: PaintOpts): Promise<PaintResult> => {
        const style = document.createElement('style');
        style.textContent = `
          #gp-scroller { position: fixed; inset: 0; overflow-y: scroll; background: #101010; z-index: 1; }
          #gp-row { height: 72px; margin: 8px; border-radius: 12px;
                    background: linear-gradient(90deg, #2a2a2a, #8a8a8a, #c8c8c8); }
          #gp-bar { position: fixed; left: 0; right: 0; bottom: 0; height: 72px; z-index: 5; }
        `;
        document.head.appendChild(style);

        const scroller = document.createElement('div');
        scroller.id = 'gp-scroller';
        for (let i = 0; i < 200; i += 1) {
          const row = document.createElement('div');
          row.id = 'gp-row';
          scroller.appendChild(row);
        }
        const bar = document.createElement('div');
        bar.id = 'gp-bar';
        document.body.append(scroller, bar);

        // The fill comes from the real token, so the probe measures the shipped
        // colour rather than a hardcoded copy of it.
        const hex = getComputedStyle(document.documentElement)
          .getPropertyValue('--color-surface-1')
          .trim();
        const r = parseInt(hex.slice(1, 3), 16);
        const g = parseInt(hex.slice(3, 5), 16);
        const b = parseInt(hex.slice(5, 7), 16);

        const setBar = (blur: number | null) => {
          if (blur === null) {
            bar.style.backdropFilter = 'none';
            bar.style.background = `rgb(${r}, ${g}, ${b})`;
          } else {
            bar.style.backdropFilter = `blur(${blur}px) saturate(${opts.saturate}%)`;
            bar.style.background = `rgba(${r}, ${g}, ${b}, ${opts.alpha})`;
          }
        };

        const run = (blur: number | null) =>
          new Promise<number[]>((resolve) => {
            setBar(blur);
            scroller.scrollTop = 0;
            const deltas: number[] = [];
            let last = performance.now();
            let n = 0;
            const tick = () => {
              const now = performance.now();
              deltas.push(now - last);
              last = now;
              scroller.scrollTop += 6;
              n += 1;
              if (n < opts.frames) requestAnimationFrame(tick);
              else resolve(deltas);
            };
            requestAnimationFrame(tick);
          });

        const stats = (samples: number[]) => {
          const sorted = [...samples].sort((x, y) => x - y);
          const at = (q: number) =>
            sorted[Math.min(sorted.length - 1, Math.floor(q * sorted.length))];
          return { p50: at(0.5) ?? 0, p95: at(0.95) ?? 0 };
        };

        // Discard one warm-up run so layer creation isn't charged to a sample.
        await run(null);
        const solid = stats(await run(null));
        const glass: PaintResult['glass'] = [];
        for (const blur of opts.blurs) {
          glass.push({ blur, ...stats(await run(blur)) });
        }

        scroller.remove();
        bar.remove();
        style.remove();
        return { solid, glass };
      },
      { blurs: BLURS, saturate: SATURATE, alpha: PROBE_ALPHA, frames: FRAMES } satisfies PaintOpts,
    );

    lines.push('');
    lines.push(
      `PAINT COST — 200-row scroller, scripted scroll, headless Chromium, alpha ${PROBE_ALPHA}`,
    );
    lines.push(
      `  solid (no filter):        p50 ${paint.solid.p50.toFixed(2)}ms  p95 ${paint.solid.p95.toFixed(2)}ms`,
    );
    for (const g of paint.glass) {
      lines.push(
        `  glass blur ${String(g.blur).padStart(2)}px:        p50 ${g.p50.toFixed(2)}ms  p95 ${g.p95.toFixed(2)}ms` +
          `   (delta p50 ${(g.p50 - paint.solid.p50).toFixed(2)}ms, +${(((g.p50 - paint.solid.p50) / paint.solid.p50) * 100).toFixed(0)}%)`,
      );
    }
    lines.push('');

    console.log(lines.join('\n'));

    // Reported, not asserted as a budget: a headless Chromium frame interval is
    // not the WebKitGTK or Android figure, and this probe must stay green
    // whether or not glass is ever enabled. A run that never completes the
    // scroll would still fail — the samples have to arrive to get here.
    expect(paint.solid.p50).toBeGreaterThan(0);
    expect(paint.glass.length).toBe(BLURS.length);
    for (const g of paint.glass) {
      expect(pct([g.p50, g.p95], 0.5)).toBeGreaterThan(0);
    }

    // --- 4. evidence: the candidate envelope over real app content ----------
    const barId = 'gp-evidence-bar';
    await page.evaluate(
      ({
        id,
        blur,
        saturate,
        alpha,
      }: {
        id: string;
        blur: number;
        saturate: number;
        alpha: number;
      }) => {
        const hex = getComputedStyle(document.documentElement)
          .getPropertyValue('--color-surface-1')
          .trim();
        const r = parseInt(hex.slice(1, 3), 16);
        const g = parseInt(hex.slice(3, 5), 16);
        const b = parseInt(hex.slice(5, 7), 16);
        const bar = document.createElement('div');
        bar.id = id;
        bar.style.cssText = [
          'position:fixed',
          'left:0',
          'right:0',
          'bottom:0',
          'height:72px',
          'z-index:40',
          `background:rgba(${r},${g},${b},${alpha})`,
          `backdrop-filter:blur(${blur}px) saturate(${saturate}%)`,
          `-webkit-backdrop-filter:blur(${blur}px) saturate(${saturate}%)`,
          'border-top:1px solid rgba(255,255,255,0.08)',
          'display:flex',
          'align-items:center',
          'padding:0 16px',
          `color:var(--text-primary)`,
        ].join(';');
        bar.textContent = `glass candidate — blur ${blur}px · saturate ${saturate}% · alpha ${alpha}`;
        document.body.appendChild(bar);
      },
      { id: barId, blur: BLURS[0] ?? 20, saturate: SATURATE, alpha: PROBE_ALPHA },
    );

    for (const [name, size] of [
      ['desktop', DESKTOP_VIEWPORT],
      ['phone', PHONE_VIEWPORT],
    ] as const) {
      await page.setViewportSize(size);
      await captureScreenshot('glass-candidate-bar', name);
    }

    await page.evaluate((id: string) => document.getElementById(id)?.remove(), barId);
  });

  /**
   * Bar glass — the widening question, measured before anything is widened.
   *
   * ADR-0008's allow-list is "overlays only, and exactly one bar: the
   * now-playing one". BitChord ships the *other* arrangement — glass on the
   * navigation bars — so this test asks the two questions that decide whether
   * the allow-list can follow it:
   *
   *   1. **Does the bar have a backdrop at all?** This is a fact about *our*
   *      shell, not about the idea, and it is not the same on both breakpoints.
   *      `+layout.svelte` puts the desktop `Sidebar` in a flex row *beside*
   *      `<main>`, and `main` is its own scroll container — so nothing is ever
   *      painted under the sidebar, and a `backdrop-filter` there samples a
   *      static background: the whole cost of a blurred pane for none of the
   *      effect. The phone `BottomNav` is `fixed` and floats over `main`, so
   *      content really does pass beneath it. The test measures that asymmetry
   *      two ways — geometrically (does the bar's box intersect the scroller's
   *      box?) and in pixels (does the bar's rendering change when the content
   *      beneath it scrolls?) — because reasoning from the markup is exactly
   *      what the last envelope got away with and shouldn't have.
   *
   *   2. **What does blurring it cost?** Same scripted scroll as the synthetic
   *      probe above, but over the *real* shell: the shipped bar versus the
   *      candidate treatment, on the real compositing stack rather than a
   *      detached 200-row div.
   *
   * Only sample arrival is asserted. Frame intervals from headless Chromium are
   * not the WebKitGTK or Android figure — they are the transferable *delta*, and
   * they are reported for the ADR rather than pinned as a budget.
   */
  test('bar glass: does each nav bar have a backdrop, and what does blurring it cost', async ({
    page,
    captureScreenshot,
  }) => {
    // Two breakpoints, a scroll-and-photograph pass and five 120-frame paint
    // runs each: this is a measurement, not a UI assertion, and it cannot fit
    // the suite's 30s UI budget without being flaky rather than slow.
    test.slow();

    const lines: string[] = [];
    lines.push('');
    lines.push('BAR GLASS — backdrop presence and paint cost (the widening question)');

    for (const [name, size, barSelector] of [
      ['desktop', DESKTOP_VIEWPORT, 'aside'],
      ['phone', PHONE_VIEWPORT, 'nav[aria-label="Bottom navigation"]'],
    ] as const) {
      await page.setViewportSize(size);
      await page.goto('/');
      await expect(page.getByRole('heading', { level: 1 })).toBeVisible();

      // --- setup: guaranteed scrollable content + the candidate treatment ----
      // A tall filler guarantees something to scroll on both breakpoints: the
      // seeded fixture library is far too small, and a "static backdrop" result
      // would otherwise be an artefact of an empty page rather than a fact
      // about the shell.
      const geometry = await page.evaluate(
        ({
          sel,
          alpha,
          saturate,
          blur,
        }: {
          sel: string;
          alpha: number;
          saturate: number;
          blur: number;
        }) => {
          const bar = document.querySelector(sel);
          const main = document.getElementById('main-content');
          if (!(bar instanceof HTMLElement) || !(main instanceof HTMLElement)) {
            throw new Error(`missing ${sel} or #main-content`);
          }

          const style = document.createElement('style');
          style.id = 'gp-bar-style';
          style.textContent = [
            '#main-content { scroll-behavior: auto !important; }',
            '#gp-filler { height: 6000px;',
            '  background: linear-gradient(180deg, #141414, #b0b0b0, #262626, #d0d0d0); }',
          ].join('\n');
          document.head.appendChild(style);

          const filler = document.createElement('div');
          filler.id = 'gp-filler';
          main.appendChild(filler);

          // The candidate treatment, from the real token — so the bar's pixels
          // become a function of its backdrop. An opaque bar can never differ
          // between two frames, which would make the pixel test vacuous.
          const hex = getComputedStyle(document.documentElement)
            .getPropertyValue('--color-surface-1')
            .trim();
          const r = parseInt(hex.slice(1, 3), 16);
          const g = parseInt(hex.slice(3, 5), 16);
          const b = parseInt(hex.slice(5, 7), 16);
          bar.dataset.gpPriorBackground = bar.style.background;
          bar.dataset.gpPriorFilter = bar.style.backdropFilter;
          bar.style.background = `rgba(${r},${g},${b},${alpha})`;
          bar.style.backdropFilter = `blur(${blur}px) saturate(${saturate}%)`;

          // The geometric half, independent of pixels: does the bar's box
          // intersect the scroller's box at all? Zero area means no scroll
          // frame is ever composited underneath it.
          const barRect = bar.getBoundingClientRect();
          const mainRect = main.getBoundingClientRect();
          const overlapW = Math.max(
            0,
            Math.min(barRect.right, mainRect.right) - Math.max(barRect.left, mainRect.left),
          );
          const overlapH = Math.max(
            0,
            Math.min(barRect.bottom, mainRect.bottom) - Math.max(barRect.top, mainRect.top),
          );

          return {
            barW: Math.round(barRect.width),
            barH: Math.round(barRect.height),
            barX: Math.round(barRect.left),
            mainW: Math.round(mainRect.width),
            mainH: Math.round(mainRect.height),
            scrollable: main.scrollHeight - main.clientHeight,
            overlapArea: Math.round(overlapW * overlapH),
          };
        },
        { sel: barSelector, alpha: PROBE_ALPHA, saturate: SATURATE, blur: BLURS[0] ?? 20 },
      );

      // --- pixel half: does the bar's rendering move when content scrolls? ---
      const settle = () =>
        page.evaluate(
          () =>
            new Promise<void>((resolve) =>
              requestAnimationFrame(() => requestAnimationFrame(() => resolve())),
            ),
        );
      const scrollTo = (top: number) =>
        page.evaluate((y: number) => {
          const main = document.getElementById('main-content');
          if (main) main.scrollTop = y;
        }, top);

      const bar = page.locator(barSelector).first();
      await scrollTo(0);
      await settle();
      const unscrolled = await bar.screenshot();
      await scrollTo(3000);
      await settle();
      const scrolled = await bar.screenshot();
      const backdropMoved = !unscrolled.equals(scrolled);

      // --- evidence, with the candidate treatment live and content under it --
      await captureScreenshot('glass-candidate-navbar', name);

      // --- cost: shipped bar vs the candidate, over the real shell -----------
      const cost = await page.evaluate(
        async (opts: {
          sel: string;
          blurs: number[];
          saturate: number;
          alpha: number;
          frames: number;
        }) => {
          const barEl = document.querySelector(opts.sel);
          const main = document.getElementById('main-content');
          if (!(barEl instanceof HTMLElement) || !(main instanceof HTMLElement)) {
            throw new Error('missing bar or #main-content');
          }
          const hex = getComputedStyle(document.documentElement)
            .getPropertyValue('--color-surface-1')
            .trim();
          const r = parseInt(hex.slice(1, 3), 16);
          const g = parseInt(hex.slice(3, 5), 16);
          const b = parseInt(hex.slice(5, 7), 16);

          const setBar = (blur: number | null) => {
            barEl.style.backdropFilter =
              blur === null ? 'none' : `blur(${blur}px) saturate(${opts.saturate}%)`;
            barEl.style.background =
              blur === null ? `rgb(${r}, ${g}, ${b})` : `rgba(${r}, ${g}, ${b}, ${opts.alpha})`;
          };

          const run = (blur: number | null) =>
            new Promise<number[]>((resolve) => {
              setBar(blur);
              main.scrollTop = 0;
              const deltas: number[] = [];
              let last = performance.now();
              let n = 0;
              const tick = () => {
                const now = performance.now();
                deltas.push(now - last);
                last = now;
                main.scrollTop += 8;
                n += 1;
                if (n < opts.frames) requestAnimationFrame(tick);
                else resolve(deltas);
              };
              requestAnimationFrame(tick);
            });

          const stats = (samples: number[]) => {
            const sorted = [...samples].sort((x, y) => x - y);
            const at = (q: number) =>
              sorted[Math.min(sorted.length - 1, Math.floor(q * sorted.length))];
            return { p50: at(0.5) ?? 0, p95: at(0.95) ?? 0 };
          };

          // Discard one warm-up run so layer creation isn't charged to a sample.
          await run(null);
          const solid = stats(await run(null));
          const glass: Array<{ blur: number; p50: number; p95: number }> = [];
          for (const blur of opts.blurs) glass.push({ blur, ...stats(await run(blur)) });
          return { solid, glass };
        },
        { sel: barSelector, blurs: BLURS, saturate: SATURATE, alpha: PROBE_ALPHA, frames: FRAMES },
      );

      lines.push('');
      lines.push(
        `  ${name.padEnd(8)} bar ${geometry.barW}×${geometry.barH} at x=${geometry.barX}` +
          ` · scroller ${geometry.mainW}×${geometry.mainH} · scrollable ${geometry.scrollable}px`,
      );
      lines.push(
        `           overlap with the scroller: ${geometry.overlapArea}px²` +
          (geometry.overlapArea === 0
            ? '  → nothing is ever painted under this bar'
            : '  → content does pass beneath it'),
      );
      lines.push(
        `           pixels after scrolling content 3000px: ${backdropMoved ? 'changed' : 'unchanged'}` +
          (backdropMoved
            ? '  → the backdrop is live'
            : '  → the backdrop is static; blur costs and shows nothing here'),
      );
      lines.push(
        `           paint over the real shell, alpha ${PROBE_ALPHA}:` +
          ` shipped p50 ${cost.solid.p50.toFixed(2)}ms  p95 ${cost.solid.p95.toFixed(2)}ms`,
      );
      for (const g of cost.glass) {
        const delta = g.p50 - cost.solid.p50;
        lines.push(
          `             glass ${String(g.blur).padStart(2)}px: p50 ${g.p50.toFixed(2)}ms` +
            `  p95 ${g.p95.toFixed(2)}ms   (delta p50 ${delta.toFixed(2)}ms,` +
            ` +${((delta / cost.solid.p50) * 100).toFixed(0)}%)`,
        );
      }
      if (geometry.overlapArea === 0) {
        lines.push(
          '             (this bar has no moving backdrop, so a delta here is cost with' +
            ' no visible effect; the 40px figure disagreed in sign between runs, so read the' +
            ' series as "costs something, shows nothing" rather than as a measured slope)',
        );
      }

      // --- restore the shell to exactly what shipped -------------------------
      await page.evaluate(
        ({ sel }: { sel: string }) => {
          const barEl = document.querySelector(sel);
          if (barEl instanceof HTMLElement) {
            barEl.style.background = barEl.dataset.gpPriorBackground ?? '';
            barEl.style.backdropFilter = barEl.dataset.gpPriorFilter ?? '';
            delete barEl.dataset.gpPriorBackground;
            delete barEl.dataset.gpPriorFilter;
          }
          document.getElementById('gp-filler')?.remove();
          document.getElementById('gp-bar-style')?.remove();
        },
        { sel: barSelector },
      );

      // Reported, not asserted as a budget — same contract as the synthetic
      // probe above. What must hold is that the samples arrived.
      expect(cost.solid.p50).toBeGreaterThan(0);
      expect(cost.glass.length).toBe(BLURS.length);
      for (const g of cost.glass) {
        expect(pct([g.p50, g.p95], 0.5)).toBeGreaterThan(0);
      }
    }

    console.log(lines.join('\n'));
  });

  test.describe('the signed-out landing nav', () => {
    test.use({ tauriMock: { authenticated: false } });

    /**
     * Sticky-header glass — the third arrangement, and the one the bar probe's
     * geometry check *cannot* read. The one shipped instance after the doc-frame
     * redesign is the signed-out landing nav; it is measured here because it still
     * carries `.glass`.
     *
     * The bar probe decides "does content pass beneath this bar?" from the overlap
     * between the bar's box and the scroller's box. That works for the sidebar (a
     * flex sibling: exactly 0 px²) and for the dock (fixed, outside the scroller:
     * an honest overlap). It does **not** work for a sticky *child* of the
     * scroller — Home's header and the landing nav are inside `#main-content` by
     * definition (`+page.svelte`, `Landing.svelte`, both `sticky top-0`), so their
     * boxes overlap it with or without a backdrop. The number is true and says
     * nothing. A second notion is therefore needed before this arrangement can be
     * priced:
     *
     *   - **pinned** — after the scroller advances, does the bar's viewport box
     *     stay put (within 1 px) while `scrollTop` moved? An in-flow element rides
     *     up with the content; a sticky one does not. *Pinned and overlapping the
     *     scroller* is what "content passes beneath it" means for a child of the
     *     scroller — and it is also what excludes a non-sticky child, which the
     *     overlap figure alone would wrongly admit.
     *   - **pixels** — the bar probe's live-backdrop test, unchanged: the bar's
     *     own rendering must change when the content beneath it moves. An opaque
     *     bar fails this by construction.
     *
     * Unlike the bar probe, the admissibility findings *are* asserted: this is the
     * evidence that justifies glass on the header, so a layout change that
     * unpins it or stops content from passing beneath must fail here rather than
     * quietly invalidate the ADR. The cost half stays reported — a headless
     * Chromium interval is not the WebKitGTK or Android figure.
     */
    test('sticky header glass: pinned over moving content, and what blurring it costs', async ({
      page,
      captureScreenshot,
    }) => {
      test.slow();

      const lines: string[] = [];
      lines.push('');
      lines.push('STICKY HEADER GLASS — the third arrangement (a bar inside the scroller)');
      lines.push(
        '  The signed-out landing nav (`#main-content header.sticky`); the authenticated' +
          ' Home lost its shelf header in the doc-frame redesign',
      );

      for (const [name, size] of [
        ['desktop', DESKTOP_VIEWPORT],
        ['phone', PHONE_VIEWPORT],
      ] as const) {
        await page.setViewportSize(size);
        await page.goto('/');
        await expect(page.getByRole('heading', { level: 1 })).toBeVisible();

        const sel = '#main-content header.sticky';

        // --- setup: guaranteed scrollable content + the candidate treatment ----
        const before = await page.evaluate(
          ({
            sel: selector,
            alpha,
            saturate,
            blur,
          }: {
            sel: string;
            alpha: number;
            saturate: number;
            blur: number;
          }) => {
            const bar = document.querySelector(selector);
            const main = document.getElementById('main-content');
            if (!(bar instanceof HTMLElement) || !(main instanceof HTMLElement)) {
              throw new Error(`missing ${selector} or #main-content`);
            }

            const style = document.createElement('style');
            style.id = 'gp-sticky-style';
            style.textContent = [
              '#main-content { scroll-behavior: auto !important; }',
              '#gp-filler { height: 6000px;',
              '  background: linear-gradient(180deg, #141414, #b0b0b0, #262626, #d0d0d0); }',
            ].join('\n');
            document.head.appendChild(style);

            const filler = document.createElement('div');
            filler.id = 'gp-filler';
            main.appendChild(filler);

            // Same candidate treatment as the bar probe, from the real token.
            const hex = getComputedStyle(document.documentElement)
              .getPropertyValue('--color-surface-1')
              .trim();
            const r = parseInt(hex.slice(1, 3), 16);
            const g = parseInt(hex.slice(3, 5), 16);
            const b = parseInt(hex.slice(5, 7), 16);
            bar.dataset.gpPriorBackground = bar.style.background;
            bar.dataset.gpPriorFilter = bar.style.backdropFilter;
            bar.style.background = `rgba(${r},${g},${b},${alpha})`;
            bar.style.backdropFilter = `blur(${blur}px) saturate(${saturate}%)`;

            const barRect = bar.getBoundingClientRect();
            const mainRect = main.getBoundingClientRect();
            const overlapW = Math.max(
              0,
              Math.min(barRect.right, mainRect.right) - Math.max(barRect.left, mainRect.left),
            );
            const overlapH = Math.max(
              0,
              Math.min(barRect.bottom, mainRect.bottom) - Math.max(barRect.top, mainRect.top),
            );

            return {
              barW: Math.round(barRect.width),
              barH: Math.round(barRect.height),
              barTop: barRect.top,
              mainW: Math.round(mainRect.width),
              mainH: Math.round(mainRect.height),
              scrollable: main.scrollHeight - main.clientHeight,
              overlapArea: Math.round(overlapW * overlapH),
            };
          },
          { sel, alpha: PROBE_ALPHA, saturate: SATURATE, blur: BLURS[0] ?? 20 },
        );

        // --- pinned + pixels: does the bar hold still while content moves? -----
        const settle = () =>
          page.evaluate(
            () =>
              new Promise<void>((resolve) =>
                requestAnimationFrame(() => requestAnimationFrame(() => resolve())),
              ),
          );
        const scrollTo = (top: number) =>
          page.evaluate((y: number) => {
            const main = document.getElementById('main-content');
            if (main) main.scrollTop = y;
          }, top);

        const bar = page.locator(sel).first();
        await scrollTo(0);
        await settle();
        const unscrolled = await bar.screenshot();
        await scrollTo(3000);
        await settle();
        const scrolled = await bar.screenshot();
        const backdropMoved = !unscrolled.equals(scrolled);

        const after = await page.evaluate((selector: string) => {
          const el = document.querySelector(selector);
          const main = document.getElementById('main-content');
          return {
            barTop: el ? el.getBoundingClientRect().top : Number.NaN,
            scrollTop: main?.scrollTop ?? 0,
          };
        }, sel);
        // Pinned = the box's viewport top did not ride up with the scroller.
        const pinned = Math.abs(after.barTop - before.barTop) <= 1 && after.scrollTop > 500;

        // --- evidence, with the candidate treatment live and content under it --
        await captureScreenshot('glass-candidate-sticky-header', name);

        // --- cost: shipped header vs the candidate, over the real shell --------
        const cost = await page.evaluate(
          async (opts: {
            sel: string;
            blurs: number[];
            saturate: number;
            alpha: number;
            frames: number;
          }) => {
            const barEl = document.querySelector(opts.sel);
            const main = document.getElementById('main-content');
            if (!(barEl instanceof HTMLElement) || !(main instanceof HTMLElement)) {
              throw new Error('missing header or #main-content');
            }
            const hex = getComputedStyle(document.documentElement)
              .getPropertyValue('--color-surface-1')
              .trim();
            const r = parseInt(hex.slice(1, 3), 16);
            const g = parseInt(hex.slice(3, 5), 16);
            const b = parseInt(hex.slice(5, 7), 16);

            const setBar = (blur: number | null) => {
              barEl.style.backdropFilter =
                blur === null ? 'none' : `blur(${blur}px) saturate(${opts.saturate}%)`;
              barEl.style.background =
                blur === null ? `rgb(${r}, ${g}, ${b})` : `rgba(${r}, ${g}, ${b}, ${opts.alpha})`;
            };

            const run = (blur: number | null) =>
              new Promise<number[]>((resolve) => {
                setBar(blur);
                main.scrollTop = 0;
                const deltas: number[] = [];
                let last = performance.now();
                let n = 0;
                const tick = () => {
                  const now = performance.now();
                  deltas.push(now - last);
                  last = now;
                  main.scrollTop += 8;
                  n += 1;
                  if (n < opts.frames) requestAnimationFrame(tick);
                  else resolve(deltas);
                };
                requestAnimationFrame(tick);
              });

            const stats = (samples: number[]) => {
              const sorted = [...samples].sort((x, y) => x - y);
              const at = (q: number) =>
                sorted[Math.min(sorted.length - 1, Math.floor(q * sorted.length))];
              return { p50: at(0.5) ?? 0, p95: at(0.95) ?? 0 };
            };

            // Discard one warm-up run so layer creation isn't charged to a sample.
            await run(null);
            const solid = stats(await run(null));
            const glass: Array<{ blur: number; p50: number; p95: number }> = [];
            for (const blur of opts.blurs) glass.push({ blur, ...stats(await run(blur)) });
            return { solid, glass };
          },
          { sel, blurs: BLURS, saturate: SATURATE, alpha: PROBE_ALPHA, frames: FRAMES },
        );

        lines.push('');
        lines.push(
          `  ${name.padEnd(8)} header ${before.barW}×${before.barH} · scroller ${before.mainW}×${before.mainH}` +
            ` · scrollable ${before.scrollable}px`,
        );
        lines.push(
          `           pinned over the scroller: ${pinned ? 'yes' : 'NO'}` +
            ` (viewport top ${before.barTop.toFixed(0)} → ${after.barTop.toFixed(0)}px` +
            ` while scrollTop went 0 → ${after.scrollTop.toFixed(0)}px)`,
        );
        lines.push(
          `           box overlap with the scroller: ${before.overlapArea}px² (true for any child —` +
            ' the pinning above is the part that carries the verdict)',
        );
        lines.push(
          `           pixels after scrolling content 3000px: ${backdropMoved ? 'changed' : 'unchanged'}` +
            (backdropMoved
              ? '  → the backdrop is live'
              : '  → static; blur costs and shows nothing'),
        );
        lines.push(
          `           paint over the real shell, alpha ${PROBE_ALPHA}:` +
            ` shipped p50 ${cost.solid.p50.toFixed(2)}ms  p95 ${cost.solid.p95.toFixed(2)}ms`,
        );
        for (const g of cost.glass) {
          const delta = g.p50 - cost.solid.p50;
          lines.push(
            `             glass ${String(g.blur).padStart(2)}px: p50 ${g.p50.toFixed(2)}ms` +
              `  p95 ${g.p95.toFixed(2)}ms   (delta p50 ${delta.toFixed(2)}ms,` +
              ` +${((delta / cost.solid.p50) * 100).toFixed(0)}%)`,
          );
        }

        // --- restore the shell to exactly what shipped ------------------------
        await page.evaluate((selector: string) => {
          const barEl = document.querySelector(selector);
          if (barEl instanceof HTMLElement) {
            barEl.style.background = barEl.dataset.gpPriorBackground ?? '';
            barEl.style.backdropFilter = barEl.dataset.gpPriorFilter ?? '';
            delete barEl.dataset.gpPriorBackground;
            delete barEl.dataset.gpPriorFilter;
          }
          document.getElementById('gp-filler')?.remove();
          document.getElementById('gp-sticky-style')?.remove();
        }, sel);

        // The admissibility findings are asserted (see the doc comment): pinned,
        // overlapping, and a live backdrop are what let glass onto this surface.
        expect(before.scrollable, `${name}: the scroller must actually scroll`).toBeGreaterThan(
          3000,
        );
        expect(
          before.overlapArea,
          `${name}: the header must sit over the scroller`,
        ).toBeGreaterThan(0);
        expect(pinned, `${name}: the header must be pinned while content moves`).toBe(true);
        expect(backdropMoved, `${name}: the header's backdrop must be live`).toBe(true);

        // Cost stays reported — samples must arrive, no budget is pinned.
        expect(cost.solid.p50).toBeGreaterThan(0);
        expect(cost.glass.length).toBe(BLURS.length);
        for (const g of cost.glass) {
          expect(pct([g.p50, g.p95], 0.5)).toBeGreaterThan(0);
        }
      }

      console.log(lines.join('\n'));
    });
  });
});
