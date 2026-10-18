import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { DESKTOP_VIEWPORT, PHONE_VIEWPORT, expect, test } from './fixtures/test';

/**
 * ADR-0008 evidence — the two surfaces the tier was built for, rendered by a
 * real engine (Blink), with the shipped tokens.
 *
 * This is an *assertion* spec, not a screenshot run: each capture is anchored
 * on a computed style read out of the live document, so the pictures cannot
 * show a treatment the code does not actually apply. It closes the loop the
 * slice-18a probe opened analytically — the probe *computed* the composite
 * contrast from the tokens, and this reads what the engine actually painted.
 *
 * Covered:
 *   1. the now-playing bar (the surface the probe priced),
 *   2. the nav dock — added by ADR-0008's addendum, admissible because it is
 *      `fixed` over the scroller rather than because it is a bar,
 *   3. the full player — glass header, the ambient cover wash behind it, and
 *      the queue sheet,
 *   4. the "Reduce transparency" opt-out, which must render the *same* layout
 *      with no `backdrop-filter` at all.
 *
 * Deliberately NOT asserted here: frame cost. Chromium's numbers are not the
 * Android WebView's or WebKitGTK's; both are named as unverified risks in
 * ADR-0008 and owed as device measurements.
 */

const GLASS_KEY = 'resonance.reduce_transparency';

/**
 * The scrim's geometry, read from the *shipped* CSS so this file and
 * `ambient-contrast.test.ts` can never disagree about where the plateau ends.
 * The unit test pins the contrast maths at the design floor; this spec pins the
 * geometry of the real, rendered layout against the same rule.
 */
const { plateauPct: PLATEAU_PCT, fadeEndPct: FADE_END_PCT } = (() => {
  const css = readFileSync(resolve(process.cwd(), 'src/app.css'), 'utf8');
  const rule = css.match(/\.ambient-scrim-bottom\s*\{([^}]*)\}/);
  if (!rule) throw new Error('.ambient-scrim-bottom not found in app.css');
  const stops = [...rule[1]!.matchAll(/var\(--bg\)\s+([\d.]+)%/g)].map((m) => Number(m[1]));
  return {
    plateauPct: Math.max(...stops),
    fadeEndPct: Number(/transparent\s+([\d.]+)%/.exec(rule[1]!)?.[1]),
  };
})();

/** Resize and wait for the settled layout, so bounding boxes are not stale. */
async function resizeTo(
  page: import('@playwright/test').Page,
  size: { width: number; height: number },
) {
  await page.setViewportSize(size);
  await page.evaluate(
    () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))),
  );
}

/** Computed backdrop-filter/background for every glass surface on screen. */
async function glassSurfaces(page: import('@playwright/test').Page) {
  return page.evaluate(() => {
    const nodes = Array.from(document.querySelectorAll('.glass, .glass-strong'));
    return nodes.map((node) => {
      const style = getComputedStyle(node);
      return {
        className: typeof node.className === 'string' ? node.className : '',
        backdropFilter: style.backdropFilter,
        backgroundColor: style.backgroundColor,
      };
    });
  });
}

/** Start playback from an album row so the dock renders with a live track. */
async function startPlayback(page: import('@playwright/test').Page, path = '/album/al-tidal') {
  await page.goto(path);
  // Wait for the row rather than racing a fixed click timeout: the first test in
  // this file pays the dev server's cold compile of the route, and the default
  // 10s click budget is not a budget for that.
  const play = page.getByRole('button', { name: 'Play Slow Tide' });
  await expect(play.first()).toBeVisible({ timeout: 30_000 });
  await play.first().click();
  await expect(page.locator('[aria-label="Open full player"]').first()).toBeVisible();
}

test.describe('glass surfaces (slice 18d)', () => {
  test.use({ tauriMock: { authenticated: true } });

  test('the now-playing bar and the full player render the shipped glass envelope', async ({
    page,
    captureScreenshot,
  }) => {
    await startPlayback(page);

    // Scroll the shell's real scroller so content actually sits under the bar —
    // the bar blurs what passes behind it, and with nothing behind it there is
    // nothing to see.
    await page.evaluate(() => {
      const scroller = Array.from(document.querySelectorAll('main, div')).find((el) => {
        const overflow = getComputedStyle(el).overflowY;
        return (overflow === 'auto' || overflow === 'scroll') && el.scrollHeight > el.clientHeight;
      });
      if (scroller) scroller.scrollTop = 220;
    });

    // --- 1. the bar ------------------------------------------------------
    const bar = await glassSurfaces(page);
    expect(bar.length).toBeGreaterThan(0);
    expect(
      bar.some((s) => s.backdropFilter.includes('blur')),
      'the dock applies a real backdrop-filter',
    ).toBe(true);
    // The shipped fill alpha, read from the engine rather than a copy of it.
    expect(
      bar.some((s) => /rgba\(28, 26, 23, 0\.82\)/.test(s.backgroundColor)),
      'the dock fill is surface-1 at the calibrated 0.82 alpha',
    ).toBe(true);

    for (const [name, size] of [
      ['phone', PHONE_VIEWPORT],
      ['desktop', DESKTOP_VIEWPORT],
    ] as const) {
      await page.setViewportSize(size);
      await captureScreenshot('glass-dock', name);
    }

    // --- 1b. the nav dock (ADR-0008 addendum) ----------------------------
    // Rendered only at phone width. It is the surface the bar probe measured,
    // and it is admissible because it is `fixed` over the scroller — content
    // really passes beneath it — not because it is a bar.
    await page.setViewportSize(PHONE_VIEWPORT);
    const dock = page.locator('nav[aria-label="Bottom navigation"]');
    await expect(dock).toBeVisible();
    const dockStyle = await dock.evaluate((el) => {
      const style = getComputedStyle(el);
      return { backdropFilter: style.backdropFilter, backgroundColor: style.backgroundColor };
    });
    expect(dockStyle.backdropFilter, 'the dock applies the material').toContain('blur');
    expect(dockStyle.backgroundColor, 'the dock fill is the calibrated 0.82').toMatch(
      /rgba\(28, 26, 23, 0\.82\)/,
    );

    // --- 2. the full player ---------------------------------------------
    await page.setViewportSize(PHONE_VIEWPORT);
    await page.locator('[aria-label="Open full player"]').first().click();
    const player = page.getByRole('dialog', { name: 'Full player' });
    await expect(player).toBeVisible();

    const playerSurfaces = await glassSurfaces(page);
    expect(
      playerSurfaces.some((s) => s.backdropFilter.includes('blur')),
      'the full player chrome applies a real backdrop-filter',
    ).toBe(true);
    await captureScreenshot('glass-full-player', 'phone');
    await resizeTo(page, DESKTOP_VIEWPORT);
    await captureScreenshot('glass-full-player', 'desktop');
    await resizeTo(page, PHONE_VIEWPORT);

    // --- 3. the queue sheet ---------------------------------------------
    await page.getByRole('button', { name: 'Show queue' }).click();
    await expect(page.getByRole('list', { name: 'Queue' })).toBeVisible();
    const sheet = await glassSurfaces(page);
    expect(
      sheet.some((s) => s.className.includes('glass-strong')),
      'the queue sheet uses the heavier glass material',
    ).toBe(true);
    await captureScreenshot('glass-queue-sheet', 'phone');

    await page.setViewportSize(DESKTOP_VIEWPORT);
    await captureScreenshot('glass-queue-sheet', 'desktop');
  });

  /**
   * The sticky page headers — the third arrangement the allow-list's *property*
   * admits. Home's shelf header and the signed-out landing nav are both
   * `sticky top-0` children of `#main-content`, so their content scrolls beneath
   * them; the probe measured that (pinned + live backdrop) and asserts it, so
   * this test only has to prove the *shipped* class renders the material with no
   * inline `background` still fighting it.
   */
  test('the Home shelf header wears the envelope over moving content', async ({
    page,
    captureScreenshot,
  }) => {
    await page.goto('/');
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
    const header = page.locator('#main-content header.sticky').first();
    await expect(header).toBeVisible();

    const style = await header.evaluate((el) => {
      const s = getComputedStyle(el);
      return { backdropFilter: s.backdropFilter, backgroundColor: s.backgroundColor };
    });
    expect(style.backdropFilter, 'the Home header applies the material').toContain('blur');
    expect(style.backgroundColor, 'the Home header fill is the calibrated 0.82').toMatch(
      /rgba\(28, 26, 23, 0\.82\)/,
    );

    // Scroll the real scroller so shelf rows actually sit under the header —
    // glass with nothing behind it has nothing to show.
    await page.evaluate(() => {
      const scroller = document.getElementById('main-content');
      if (scroller) scroller.scrollTop = 600;
    });
    await captureScreenshot('glass-sticky-header', 'desktop');
    await page.setViewportSize(PHONE_VIEWPORT);
    await captureScreenshot('glass-sticky-header', 'phone');
  });

  /**
   * The geometry half of the ambient contract. `ambient-contrast.test.ts`
   * proves the scrim keeps text readable *given* the text is inside the
   * plateau; this proves it actually is, in the rendered layout, at both
   * viewports — because the player is a centred column whose art is sized in
   * `vh`, so a layout change can move text into the wash without touching any
   * CSS value the unit test reads.
   */
  test('the text band sits inside the scrim plateau, and the art above it stays vivid', async ({
    page,
  }) => {
    await startPlayback(page);
    await page.locator('[aria-label="Open full player"]').first().click();
    const player = page.getByRole('dialog', { name: 'Full player' });
    await expect(player).toBeVisible();

    for (const [label, size] of [
      ['phone', PHONE_VIEWPORT],
      ['desktop', DESKTOP_VIEWPORT],
    ] as const) {
      await resizeTo(page, size);

      // The topmost and bottom-most text that sits over the artwork: the title
      // and the boundary readout row.
      const anchors = [player.locator('h2').first(), player.getByText(/CROSSFADE/).first()];
      for (const anchor of anchors) {
        const box = await anchor.boundingBox();
        expect(box, `${label}: anchor should be rendered`).not.toBeNull();
        const fromBottom = ((size.height - box!.y) / size.height) * 100;
        expect(
          fromBottom,
          `${label}: text at ${fromBottom.toFixed(1)}% from the bottom must sit inside the ${PLATEAU_PCT}% plateau`,
        ).toBeLessThanOrEqual(PLATEAU_PCT);
      }

      // ...and the hero has to still be vivid, or the wash is doing nothing.
      // `img` rather than `.vinyl-stage` so this holds in every vinyl mode.
      const art = await player.locator('img').first().boundingBox();
      expect(art, `${label}: album art should be rendered`).not.toBeNull();
      const artTopFromBottom = ((size.height - art!.y) / size.height) * 100;
      expect(
        artTopFromBottom,
        `${label}: art top at ${artTopFromBottom.toFixed(1)}% must be above the ${FADE_END_PCT}% scrim fade`,
      ).toBeGreaterThan(FADE_END_PCT);
    }
  });

  test('the opt-out renders the same layout with no blur at all', async ({
    page,
    captureScreenshot,
  }) => {
    await page.addInitScript((key: string) => localStorage.setItem(key, 'true'), GLASS_KEY);
    await startPlayback(page);

    // The preference is applied to <html>, not by the component.
    await expect(page.locator('html')).toHaveAttribute('data-transparency', 'reduced');

    const surfaces = await glassSurfaces(page);
    expect(surfaces.length).toBeGreaterThan(0);
    expect(
      surfaces.every((s) => s.backdropFilter === 'none'),
      'every glass surface drops its backdrop-filter',
    ).toBe(true);
    expect(
      surfaces.some((s) => s.backgroundColor.includes('28, 26, 23')),
      'the opaque fallback keeps the same colour',
    ).toBe(true);

    await page.setViewportSize(PHONE_VIEWPORT);
    await captureScreenshot('glass-opt-out', 'phone');
  });

  // The signed-out landing nav is the same arrangement as the shelf header —
  // a `sticky top-0` child of the scroller — but it renders only when there is
  // no session, so it needs its own test (and its own auth fixture).
  test.describe('the signed-out landing nav', () => {
    test.use({ tauriMock: { authenticated: false } });

    test('wears the same envelope', async ({ page, captureScreenshot }) => {
      await page.goto('/');
      const nav = page.locator('#main-content header.sticky').first();
      await expect(nav).toBeVisible();

      const style = await nav.evaluate((el) => {
        const s = getComputedStyle(el);
        return { backdropFilter: s.backdropFilter, backgroundColor: s.backgroundColor };
      });
      expect(style.backdropFilter, 'the landing nav applies the material').toContain('blur');
      expect(style.backgroundColor, 'the landing nav fill is the calibrated 0.82').toMatch(
        /rgba\(28, 26, 23, 0\.82\)/,
      );

      await captureScreenshot('glass-landing-nav', 'desktop');
      await page.setViewportSize(PHONE_VIEWPORT);
      await captureScreenshot('glass-landing-nav', 'phone');
    });
  });
});
