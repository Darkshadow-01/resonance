import type { Page } from '@playwright/test';
import { test, expect } from './fixtures/test';

/**
 * CS-4: global shortcuts (`Space`, arrows) used to be intercepted even while
 * focus sat on a control with its own keyboard contract — a button, link,
 * slider, scroll region — or while a dialog/menu was open, swallowing the
 * native activation and double-firing play/pause on a focused TrackRow.
 *
 * `shouldIgnoreGlobalShortcut` (src/lib/services/keyboardShortcuts.ts)
 * scopes the global bindings out. The unit tests cover the predicate and the
 * handler in jsdom; this file pins the states jsdom cannot reproduce: real
 * native button activation, real scroll metrics for a focused scroll region,
 * and real focus/tab semantics in the assembled app.
 */

/** Dispatch a synthetic keydown and report whether the app default-prevented it. */
async function probeKey(
  page: Page,
  opts: { code: string; key?: string; target: string },
): Promise<boolean> {
  return page.evaluate((o: { code: string; key?: string; target: string }) => {
    const el = document.querySelector(o.target);
    if (!el) throw new Error(`probe target not found: ${o.target}`);
    const probe = new KeyboardEvent('keydown', {
      code: o.code,
      key: o.key ?? o.code,
      bubbles: true,
      cancelable: true,
    });
    el.dispatchEvent(probe);
    return probe.defaultPrevented;
  }, opts);
}

/** Leave focus on the document itself (what a real blur leaves behind). */
async function blurActive(page: Page): Promise<void> {
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
}

/**
 * The layout's onMount binds the handlers; a Space probe on the body is the
 * liveness signal (it is default-prevented only once they are bound).
 * Requires focus to be on the document — call it right after a goto.
 */
async function waitForShortcuts(page: Page): Promise<void> {
  await expect.poll(() => probeKey(page, { code: 'Space', target: 'body' })).toBe(true);
}

/** Start playback from an album row so the dock (seek/volume/expand) renders. */
async function startPlayback(page: Page): Promise<void> {
  await page.goto('/album/al-tidal');
  await waitForShortcuts(page);
  await page.getByRole('button', { name: 'Play Slow Tide' }).click();
  await expect(page.locator('[aria-label^="Open full player"]')).toBeVisible();
}

test.describe('Global shortcut scoping', () => {
  test.use({ tauriMock: { authenticated: true } });

  test('Space activates a focused button natively instead of being intercepted', async ({
    page,
  }) => {
    await startPlayback(page);

    const expand = page.locator('[aria-label^="Open full player"]');
    await expand.focus();
    // Not default-prevented: the button keeps its native Space activation…
    expect(
      await probeKey(page, { code: 'Space', target: '[aria-label^="Open full player"]' }),
    ).toBe(false);
    // …which the real key press then exercises.
    await page.keyboard.press('Space');
    await expect(page.getByRole('dialog', { name: 'Full player' })).toBeVisible();
  });

  test('Space is not intercepted while a link has focus but stays global on the body', async ({
    page,
  }) => {
    await page.goto('/');
    await waitForShortcuts(page);

    // The home card also renders a "Try search." link inside the aside; the
    // sidebar's own search row is the first.
    const link = page.locator('aside a[href="/search"]').first();
    await link.focus();
    expect(
      await probeKey(page, {
        code: 'Space',
        target: 'aside a[href="/search"]',
      }),
    ).toBe(false);

    // Focus back on the document: the shortcut is app-global again.
    await blurActive(page);
    expect(await probeKey(page, { code: 'Space', target: 'body' })).toBe(true);
  });

  test('arrows are not intercepted while the seek slider or volume control has focus', async ({
    page,
  }) => {
    await startPlayback(page);

    const volume = page.locator('input[aria-label="Volume"]');
    await volume.focus();
    expect(await probeKey(page, { code: 'ArrowUp', target: 'input[aria-label="Volume"]' })).toBe(
      false,
    );

    // The seek slider consumes arrows itself (WAI-ARIA APG: it must
    // preventDefault so its scrollable surface doesn't scroll — see
    // applySeekKeys), so `defaultPrevented` can't be the probe here: the
    // slider's own handler legitimately sets it. What "not intercepted" means
    // is that the *global* ArrowDown binding (volume down) stays scoped out
    // while the slider owns the key.
    const seek = page.locator('[aria-label="Seek"]').first();
    await seek.focus();
    const before = await volume.inputValue();
    await page.keyboard.press('ArrowDown');
    expect(await volume.inputValue()).toBe(before);

    // Body focus: ArrowDown must still be the global volume-down binding.
    await blurActive(page);
    const bodyBefore = await volume.inputValue();
    await page.keyboard.press('ArrowDown');
    await expect.poll(() => volume.inputValue()).not.toBe(bodyBefore);
  });

  test('arrows scroll a focused scroll region instead of being consumed', async ({ page }) => {
    await page.goto('/');
    await waitForShortcuts(page);

    // jsdom has no layout engine, so the scroll-metric branch of the
    // predicate is only honestly testable in a real browser.
    await page.evaluate(() => {
      const scroller = document.createElement('div');
      scroller.id = 'shortcut-probe-scroller';
      scroller.tabIndex = 0;
      scroller.style.cssText =
        'position: fixed; top: 10px; left: 10px; z-index: 9999; overflow-y: auto; height: 60px; width: 200px; background: rgba(0,0,0,0.8);';
      const inner = document.createElement('div');
      inner.style.height = '600px';
      scroller.appendChild(inner);
      document.body.appendChild(scroller);
    });

    const scroller = page.locator('#shortcut-probe-scroller');
    await scroller.focus();
    expect(await probeKey(page, { code: 'ArrowDown', target: '#shortcut-probe-scroller' })).toBe(
      false,
    );
    // Real key press: the region must scroll natively (a global
    // preventDefault would have swallowed this).
    await page.keyboard.press('ArrowDown');
    await expect.poll(() => scroller.evaluate((el) => el.scrollTop)).toBeGreaterThan(0);

    await scroller.evaluate((el) => el.remove());
  });

  test('shortcuts are scoped out while the full player dialog is open', async ({ page }) => {
    await startPlayback(page);
    await page.locator('[aria-label^="Open full player"]').click();
    const dialog = page.getByRole('dialog', { name: 'Full player' });
    await expect(dialog).toBeVisible();

    // Focus off the dialog's close button: the open surface alone must scope
    // the playback shortcuts out.
    await blurActive(page);
    expect(await probeKey(page, { code: 'Space', target: 'body' })).toBe(false);
    expect(await probeKey(page, { code: 'ArrowDown', target: 'body' })).toBe(false);

    // Escape has no global binding: the dialog's own listener still owns it.
    await page.keyboard.press('Escape');
    await expect(dialog).toHaveCount(0);
  });

  test('Space on a TrackRow activates only the row', async ({ page }) => {
    await page.goto('/album/al-tidal');
    await waitForShortcuts(page);

    const row = page.getByRole('button', { name: 'Play Slow Tide' });
    await row.focus();

    // The row consumes its activation keys: the keydown must never reach the
    // window-level shortcut handler — that second listener was the duplicate
    // play/pause.
    const reachedWindow = await page.evaluate(() => {
      let reached = false;
      const record = () => {
        reached = true;
      };
      window.addEventListener('keydown', record);
      try {
        // The row's play control: a real <button> whose name carries the full
        // identification, so match on the label prefix.
        const rowEl = document.querySelector('button[aria-label^="Play Slow Tide"]');
        if (!rowEl) throw new Error('track row not found');
        rowEl.dispatchEvent(
          new KeyboardEvent('keydown', {
            key: ' ',
            code: 'Space',
            bubbles: true,
            cancelable: true,
          }),
        );
      } finally {
        window.removeEventListener('keydown', record);
      }
      return reached;
    });
    expect(reachedWindow).toBe(false);

    // …and the row's own handler still played the track.
    await expect(page.locator('[aria-label="Pause"]')).toBeVisible();
  });

  test('Space on the body still toggles playback', async ({ page }) => {
    await startPlayback(page);
    await blurActive(page); // clicking the row left focus on it

    await page.keyboard.press('Space');
    await expect(page.locator('[aria-label="Play"]').first()).toBeVisible();

    await page.keyboard.press('Space');
    await expect(page.locator('[aria-label="Pause"]')).toBeVisible();
  });
});
