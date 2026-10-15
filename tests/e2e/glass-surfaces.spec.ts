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
 *   2. the full player — glass header, the ambient cover wash behind it, and
 *      the queue sheet,
 *   3. the "Reduce transparency" opt-out, which must render the *same* layout
 *      with no `backdrop-filter` at all.
 *
 * Deliberately NOT asserted here: frame cost. Chromium's numbers are not the
 * Android WebView's or WebKitGTK's; both are named as unverified risks in
 * ADR-0008 and owed as device measurements.
 */

const GLASS_KEY = 'resonance.reduce_transparency';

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
  await page.getByRole('button', { name: 'Play Slow Tide' }).click();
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
});
