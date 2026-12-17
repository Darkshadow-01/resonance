import type { Page } from '@playwright/test';
import { DESKTOP_VIEWPORT, VIEWPORT_LIST, expect, test } from './fixtures/test';

/**
 * Accessibility, beyond axe (item 9 of the launch review).
 *
 * `a11y.spec.ts` is a static axe sweep: it finds what a *machine* can judge from
 * the DOM — missing names, nested interactives, contrast, heading order. Three
 * things it cannot judge, and which are exactly the failures a keyboard or
 * screen-reader user hits first, are asserted here instead:
 *
 *   1. **Focus order.** Pressing Tab lands on controls in an order that matches
 *      what is on screen — not jumping around, not getting stuck, not landing on
 *      something invisible or unnamed. This app uses no positive `tabindex`
 *      anywhere, so the contract is simply "DOM order", and it is checkable.
 *   2. **A visible focus indicator.** `app.css` commits to one ring —
 *      `:focus-visible { outline: 2px solid var(--accent) }` — plus one
 *      `box-shadow` variant (`.focus-halo`). A control that is focused but shows
 *      nothing is unusable by keyboard, and axe reports it clean.
 *   3. **The track-change announcement.** A live region carrying the now-playing
 *      track, so a screen-reader user learns the track changed without re-reading
 *      the page. This was a real gap when this file was written; `NowPlaying`
 *      now carries the region.
 *
 * It runs in the existing `e2e` job (a new spec is auto-gated) and at both
 * viewports — the phone layout is a different interactive surface.
 */

/** How long a screen's own content may take to appear (cold Vite compile). */
const SETTLE = 25_000;

/** The focusable set, identical in layout selector and walk (order must match). */
const FOCUSABLE = [
  'a[href]',
  'button:not([disabled])',
  'input:not([disabled]):not([type="hidden"])',
  'select:not([disabled])',
  'textarea:not([disabled])',
  '[tabindex]:not([tabindex="-1"])',
].join(',');

interface Stop {
  name: string;
  tag: string;
  /** Position in document order among all focusables — the tab-order contract. */
  domIndex: number;
  /** The global `:focus-visible` ring is painting. */
  outline: boolean;
  /** The one halo variant (`.focus-halo`) is painting. */
  shadow: boolean;
  inDialog: boolean;
}

/** Read the currently focused element as a `Stop` (or `null` if focus left the page). */
async function readStop(page: Page): Promise<Stop | null> {
  return page.evaluate((selector) => {
    const active = document.activeElement as HTMLElement | null;
    if (!active || active === document.body) return null;
    const all = Array.from(document.querySelectorAll<HTMLElement>(selector));
    const index = all.indexOf(active);
    if (index === -1) return null;
    const style = getComputedStyle(active);
    return {
      name:
        active.getAttribute('aria-label')?.trim() ||
        active.textContent?.trim().slice(0, 60) ||
        active.getAttribute('title')?.trim() ||
        '',
      tag: active.tagName.toLowerCase(),
      domIndex: index,
      outline: style.outlineStyle !== 'none' && parseFloat(style.outlineWidth) > 0,
      shadow: style.boxShadow !== 'none',
      inDialog: !!active.closest('[role="dialog"]'),
    };
  }, FOCUSABLE);
}

/** Tab `times` times, collecting each stop. Stops early if focus leaves the page. */
async function walk(page: Page, times: number): Promise<Stop[]> {
  const stops: Stop[] = [];
  for (let i = 0; i < times; i++) {
    await page.keyboard.press('Tab');
    const stop = await readStop(page);
    if (!stop) break;
    stops.push(stop);
  }
  return stops;
}

/** Assert a walk is ordered, named, and visibly focused. */
function expectUsable(stops: Stop[], min: number): void {
  const described = JSON.stringify(stops.map((s) => [s.name, s.domIndex]));
  expect(stops.length, `tab stops reached: ${described}`).toBeGreaterThanOrEqual(min);

  for (const stop of stops) {
    expect(stop.name, `unnamed focus stop (${stop.tag})`).not.toBe('');
    expect(
      stop.outline || stop.shadow,
      `no visible focus indicator on "${stop.name}" (${stop.tag})`,
    ).toBe(true);
  }

  // DOM order: every stop advances. A repeat would mean a focus trap or a
  // surprise `aria-hidden`; a decrease would mean a stray positive tabindex.
  const indices = stops.map((s) => s.domIndex);
  expect(indices, `focus order off DOM order: ${described}`).toEqual(
    [...indices].sort((a, b) => a - b),
  );
}

test.describe('a11y interaction — signed in', () => {
  test.use({ tauriMock: { authenticated: true } });

  for (const [viewportName, size] of VIEWPORT_LIST) {
    test(`${viewportName}: Tab order follows DOM order, every stop named and visibly focused`, async ({
      page,
    }) => {
      await page.setViewportSize(size);
      await page.goto('/');
      await expect(page.getByRole('heading', { level: 1 })).toBeVisible({ timeout: SETTLE });

      // Nothing is focused after a load, so the first Tab lands on stop one.
      expectUsable(await walk(page, 12), 4);
    });

    test(`${viewportName}: the now-playing live region follows the track (item 9)`, async ({
      page,
    }) => {
      await page.setViewportSize(size);
      await page.goto('/album/al-tidal');

      const play = page.getByRole('button', { name: 'Play Slow Tide' }).first();
      await expect(play).toBeVisible({ timeout: SETTLE });
      await play.click();

      const region = page.getByRole('status').filter({ hasText: 'Now playing:' });
      await expect(region).toContainText('Now playing: Slow Tide', { timeout: SETTLE });

      // Advancing the queue must re-announce: a screen reader hears the text
      // change, and the region itself was already mounted before it played.
      await page.getByRole('button', { name: 'Next track' }).first().click();
      await expect(region).not.toContainText('Slow Tide', { timeout: SETTLE });
      await expect(region).toContainText('Now playing:', { timeout: SETTLE });
    });
  }

  test('desktop: the full-player dialog traps focus, and Escape is the way out', async ({
    page,
  }) => {
    await page.setViewportSize(DESKTOP_VIEWPORT);
    await page.goto('/album/al-tidal');

    const play = page.getByRole('button', { name: 'Play Slow Tide' }).first();
    await expect(play).toBeVisible({ timeout: SETTLE });
    await play.click();

    const expand = page.locator('[aria-label^="Open full player"]').first();
    await expect(expand).toBeVisible({ timeout: SETTLE });
    await expand.click();

    const dialog = page.getByRole('dialog');
    await expect(dialog).toBeVisible({ timeout: SETTLE });

    const stops = await walk(page, 12);
    // Everything the walk reached while the dialog was open stayed inside it —
    // a modal that lets focus escape sends the user to content they cannot see.
    expect(stops.length, 'the dialog exposed focusable controls').toBeGreaterThan(2);
    for (const stop of stops) {
      expect(stop.inDialog, `focus escaped the dialog to "${stop.name}" (${stop.tag})`).toBe(true);
    }

    await page.keyboard.press('Escape');
    await expect(dialog).toBeHidden({ timeout: SETTLE });
  });
});
