import { expect, test } from './fixtures/test';

/**
 * The signal-path line, seen rather than asserted in a component test.
 *
 * The audio-truth slice shipped a unit-tested string that nobody had looked at
 * in a real layout — `FLAC 24/96 → 44.1 kHz (resampled)` is ~34 characters in a
 * chip that lives in a centred column, and the dock renders it beside the
 * artist. This spec drives the real app at a narrow desktop and at the phone
 * breakpoint with the engine controller live (the audio backend follows the OS,
 * not the viewport), asserts the exact line and that nothing overflows, and
 * captures the states as evidence.
 *
 * Not captured: the `native` ("mobile output") and `HTML fallback (not gapless)`
 * branches. Both are real code paths (`NativeAudioController` and
 * `controllerKind === 'html'`, the signed-out/web build) but this harness always
 * has the Tauri engine, so a screenshot of a state the app cannot reach here
 * would be decoration. They are covered by `audioQuality.test.ts`.
 */

const NARROW_DESKTOP = { width: 900, height: 720 };
const PHONE = { width: 390, height: 844 };

async function startPlayback(page: import('@playwright/test').Page) {
  await page.goto('/album/al-tidal');
  await page.getByRole('button', { name: 'Play Slow Tide' }).click();
  await expect(page.locator('[aria-label^="Open full player"]')).toBeVisible();
}

/** No horizontal page scroll: the readout may ellipsize, never push the layout. */
async function expectNoHorizontalOverflow(page: import('@playwright/test').Page) {
  const { scroll, inner } = await page.evaluate(() => ({
    scroll: document.documentElement.scrollWidth,
    inner: window.innerWidth,
  }));
  expect(scroll, 'document must not scroll horizontally').toBeLessThanOrEqual(inner);
}

/**
 * The chip must sit inside the viewport, and if its text does not fit it must
 * be ellipsized — an overflow with `text-overflow: clip` is the "hidden badly"
 * case this spec exists to catch.
 */
async function expectReadoutFits(page: import('@playwright/test').Page) {
  const chip = page.locator('button[aria-label^="Audio signal path"]');
  await expect(chip).toBeVisible();
  const box = await chip.boundingBox();
  expect(box).not.toBeNull();
  const viewport = page.viewportSize()!;
  expect(box!.x).toBeGreaterThanOrEqual(0);
  expect(box!.x + box!.width, 'chip must not leave the viewport').toBeLessThanOrEqual(
    viewport.width + 0.5,
  );

  const span = chip.locator('span').first();
  const { overflow, textOverflow } = await span.evaluate((el) => ({
    overflow: el.scrollWidth - el.clientWidth,
    textOverflow: getComputedStyle(el).textOverflow,
  }));
  if (overflow > 1) {
    expect(textOverflow, 'clipped text must be ellipsized').toBe('ellipsis');
  }
}

test.describe('signal-path readout, in a real layout', () => {
  test.use({ tauriMock: { authenticated: true } });

  test('narrow desktop: the decoder drives the line and the output rate is compared', async ({
    page,
  }) => {
    await page.setViewportSize(NARROW_DESKTOP);
    await startPlayback(page);

    // The dock shows it from 46rem up, beside the artist.
    await expect(page.locator('text=FLAC 24/96 → 44.1 kHz (resampled)').first()).toBeVisible();
    await expectNoHorizontalOverflow(page);
    await page.screenshot({ path: 'evidence/screenshots/format-readout-desktop-dock.png' });

    await page.locator('[aria-label^="Open full player"]').click();
    const dialog = page.getByRole('dialog', { name: 'Full player' });
    await expect(dialog).toBeVisible();
    await expect(dialog.locator('text=FLAC 24/96 → 44.1 kHz (resampled)')).toBeVisible();
    await expectReadoutFits(page);
    await expectNoHorizontalOverflow(page);
    await page.screenshot({ path: 'evidence/screenshots/format-readout-desktop-player.png' });

    await dialog.getByRole('tab', { name: 'Up Next' }).click();
    await expect(dialog.getByRole('tab', { name: 'Up Next' })).toHaveAttribute(
      'aria-selected',
      'true',
    );
    await expectNoHorizontalOverflow(page);
    await page.screenshot({ path: 'evidence/screenshots/format-readout-desktop-queue.png' });
  });

  test('phone: the decoder line still fits the narrow layout', async ({ page }) => {
    await page.setViewportSize(PHONE);
    await startPlayback(page);

    await page.locator('[aria-label^="Open full player"]').click();
    const dialog = page.getByRole('dialog', { name: 'Full player' });
    await expect(dialog).toBeVisible();

    // Audio backend follows the OS, not the viewport (navigation/platform.ts),
    // so the phone breakpoint still runs the desktop engine here. The native
    // "mobile output" branch is unreachable in this harness and covered by
    // audioQuality.test.ts; this spec is about the chip fitting 390px.
    await expect(dialog.locator('text=FLAC 24/96 → 44.1 kHz (resampled)')).toBeVisible();
    await expectReadoutFits(page);
    await expectNoHorizontalOverflow(page);
    await page.screenshot({ path: 'evidence/screenshots/format-readout-phone-player.png' });

    await dialog.getByRole('button', { name: 'Show queue' }).click();
    await expect(page.getByRole('button', { name: 'Hide queue' })).toBeVisible();
    await expectNoHorizontalOverflow(page);
    await page.screenshot({ path: 'evidence/screenshots/format-readout-phone-queue.png' });
  });
});

test.describe('signal-path readout, HTML fallback', () => {
  // The engine refusing to start is the other real controller state: the app
  // falls back to the browser player and the readout appends its longest,
  // least forgiving string. Forced here rather than mocked in a component test,
  // because the risk was layout — 60 characters in a centred chip.
  test.use({ tauriMock: { authenticated: true, engineUnavailable: true } });

  test('narrow desktop: the fallback note is rendered in full and ellipsized only if it must be', async ({
    page,
  }) => {
    await page.setViewportSize(NARROW_DESKTOP);
    await startPlayback(page);

    const line = 'Ogg Vorbis 320 kbps → browser output · HTML fallback (not gapless)';
    await expect(page.locator(`text=${line}`).first()).toBeVisible();
    await expectNoHorizontalOverflow(page);
    await page.screenshot({ path: 'evidence/screenshots/format-readout-html-dock.png' });

    await page.locator('[aria-label^="Open full player"]').click();
    const dialog = page.getByRole('dialog', { name: 'Full player' });
    await expect(dialog).toBeVisible();
    await expect(dialog.locator(`text=${line}`)).toBeVisible();
    await expectReadoutFits(page);
    await expectNoHorizontalOverflow(page);
    await page.screenshot({ path: 'evidence/screenshots/format-readout-html-player.png' });
  });
});
