import { test, expect, VIEWPORTS } from './fixtures/test';

/**
 * CS-1: the dock used to wrap `NowPlaying` in a `<button>`, so any click that
 * bubbled — including a transport control or a seek — opened the full player.
 * Expansion is now a dedicated labelled control, and the mobile full player
 * gained a real close button (it previously had Escape and nothing else).
 *
 * These tests own that contract end to end; the unit tests in
 * `src/lib/components/Player/__tests__/` cover the component-local half.
 */

const FULL_PLAYER = { name: 'Full player' };

/** Start playback from an album row so the dock renders with a live track. */
async function startPlayback(page: import('@playwright/test').Page) {
  await page.goto('/album/al-tidal');
  await page.getByRole('button', { name: 'Play Slow Tide' }).click();
  await expect(page.locator('[aria-label^="Open full player"]')).toBeVisible();
}

test.describe('Dock interaction traps', () => {
  test.use({ tauriMock: { authenticated: true } });

  test('clicking Play in the dock toggles playback without opening the full player', async ({
    page,
  }) => {
    await startPlayback(page);

    const dockPlay = page.locator('[aria-label="Pause"]');
    await expect(dockPlay).toBeVisible();
    await dockPlay.click();

    // Still paused, still on the album page, full player never shown.
    await expect(page.locator('[aria-label="Play"]').first()).toBeVisible();
    await expect(page.getByRole('dialog', { name: FULL_PLAYER.name })).toHaveCount(0);
  });

  test('clicking Previous/Next in the dock does not open the full player', async ({ page }) => {
    await startPlayback(page);

    await page.locator('[aria-label="Next track"]').click();
    await page.locator('[aria-label="Previous track"]').click();

    await expect(page.getByRole('dialog', { name: FULL_PLAYER.name })).toHaveCount(0);
  });

  test('clicking the seek bar does not open the full player', async ({ page }) => {
    await startPlayback(page);

    const seek = page.locator('[aria-label="Seek"]').first();
    await expect(seek).toBeVisible();
    const box = await seek.boundingBox();
    expect(box).not.toBeNull();
    await page.mouse.click(box!.x + box!.width * 0.5, box!.y + box!.height / 2);

    await expect(page.getByRole('dialog', { name: FULL_PLAYER.name })).toHaveCount(0);
  });

  test('the dedicated expand control opens the full player', async ({ page }) => {
    await startPlayback(page);

    await page.locator('[aria-label^="Open full player"]').click();

    const player = page.getByRole('dialog', { name: FULL_PLAYER.name });
    await expect(player).toBeVisible();
    await expect(player.getByRole('heading', { name: 'Slow Tide', exact: true })).toBeVisible();
  });

  test('focus returns to the expand control after the full player closes', async ({ page }) => {
    await startPlayback(page);

    const expand = page.locator('[aria-label^="Open full player"]');
    await expand.focus();
    await page.keyboard.press('Enter');

    const player = page.getByRole('dialog', { name: FULL_PLAYER.name });
    await expect(player).toBeVisible();

    await page.keyboard.press('Escape');
    await expect(player).toHaveCount(0);

    // The dock is still mounted, so focus must land back where it started.
    await expect(expand).toBeFocused();
  });
});

test.describe('Full player dismissal', () => {
  test.use({ tauriMock: { authenticated: true } });

  test('Escape still dismisses the full player', async ({ page }) => {
    await startPlayback(page);
    await page.locator('[aria-label^="Open full player"]').click();

    const player = page.getByRole('dialog', { name: FULL_PLAYER.name });
    await expect(player).toBeVisible();

    await page.keyboard.press('Escape');
    await expect(player).toHaveCount(0);
  });

  test('close button dismisses the full player (narrow viewport, not Escape-only)', async ({
    page,
  }) => {
    await page.setViewportSize(VIEWPORTS.phone);
    await startPlayback(page);

    await page.locator('[aria-label^="Open full player"]').click();

    const player = page.getByRole('dialog', { name: FULL_PLAYER.name });
    await expect(player).toBeVisible();

    // Mobile previously rendered only a decorative handle here.
    const close = player.locator('[aria-label="Close player"]');
    await expect(close).toBeVisible();

    await close.click();
    await expect(player).toHaveCount(0);
  });

  test('the close control is the first thing focused when the player opens', async ({ page }) => {
    await page.setViewportSize(VIEWPORTS.phone);
    await startPlayback(page);
    await page.locator('[aria-label^="Open full player"]').click();

    const player = page.getByRole('dialog', { name: FULL_PLAYER.name });
    await expect(player.locator('[aria-label="Close player"]')).toBeFocused();
  });

  // Spec: the close control must be reachable on mobile *and* in narrow
  // desktop windows. 700px sits under the app's 768px breakpoint (mobile
  // layout branch of the dock), 820px just over it (desktop branch) — both
  // must end up with the same labelled, clickable control.
  for (const width of [700, 820]) {
    test(`close button dismisses the full player at ${width}px window width`, async ({ page }) => {
      await page.setViewportSize({ width, height: 800 });
      await startPlayback(page);
      const expand = page.locator('[aria-label^="Open full player"]');
      await expand.click();

      const player = page.getByRole('dialog', { name: FULL_PLAYER.name });
      await expect(player).toBeVisible();

      const close = player.locator('[aria-label="Close player"]');
      await expect(close).toBeVisible();
      await close.click();
      await expect(player).toHaveCount(0);

      // Dismissing by button (the mobile-primary path) restores focus too,
      // not just Escape.
      await expect(expand).toBeFocused();
    });
  }

  test('reduced motion collapses the full player open animation', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await startPlayback(page);
    await page.locator('[aria-label^="Open full player"]').click();

    const player = page.getByRole('dialog', { name: FULL_PLAYER.name });
    await expect(player).toBeVisible();
    expect(await page.evaluate(() => matchMedia('(prefers-reduced-motion: reduce)').matches)).toBe(
      true,
    );

    // app.css's prefers-reduced-motion block pins *every* animation to 0.01ms
    // with `!important`, which outranks the layered `.animate-slide-up`
    // utility the dialog opens with. Read it in ms whichever way Chromium
    // serialises it ('1e-05s' or '0.01ms').
    const durationMs = await player.evaluate((el) => {
      const raw = getComputedStyle(el).animationDuration.split(',')[0]!.trim();
      const value = parseFloat(raw);
      return raw.endsWith('ms') ? value : value * 1000;
    });
    expect(durationMs).toBeLessThan(50);
  });

  test('closing after the originating control unmounted raises no error', async ({
    page,
    consoleErrors,
  }) => {
    await startPlayback(page);
    await page.locator('[aria-label^="Open full player"]').click();
    const player = page.getByRole('dialog', { name: FULL_PLAYER.name });
    await expect(player).toBeVisible();

    // Unmount the dock the way the app really does it: clearing the queue
    // nulls `player.currentTrack`, so NowPlaying (and the expand control that
    // opened this dialog) stops rendering while the dialog is still open.
    // Desktop renders the queue as a permanent companion column behind the
    // "Up Next" tab; only the phone layout uses the sheet button.
    await player.getByRole('tab', { name: 'Up Next' }).click();
    await player.getByRole('button', { name: 'Clear queue' }).click();
    await expect(page.locator('[aria-label^="Open full player"]')).toHaveCount(0);

    await player.locator('[aria-label="Close player"]').click();
    await expect(player).toHaveCount(0);

    // `closeFullPlayer` restores focus only when the trigger `isConnected`;
    // assert the guard path produced no uncaught exception. Console *errors*
    // are deliberately not asserted here — the known ambient-colour CORS
    // defect (see authenticated-screens.spec.ts) logs two on every dialog open.
    const uncaught = consoleErrors.filter((text) => text.startsWith('pageerror:'));
    expect(uncaught, 'uncaught errors after closing with the trigger unmounted').toEqual([]);
  });
});
