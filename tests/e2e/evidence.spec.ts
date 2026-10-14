import {
  VIEWPORT_LIST,
  appConsoleErrors,
  expect,
  expectNoAppConsoleErrors,
  expectNoBlockedRequests,
  test,
} from './fixtures/test';

/** Tolerated console pair — the reported ambient-colour CORS defect. */
const AMBIENT_COLOR_NOISE = [
  /blocked by CORS policy: Cross origin requests are only supported for protocol schemes/,
  /Failed to load resource: net::ERR_FAILED/,
];

/**
 * Evidence-capture spec — the states the screen gallery didn't already cover.
 *
 * `authenticated-screens.spec.ts` and `public-screens.spec.ts` shoot the 15
 * gallery screens (landing, login, home, browse, album, artist, search,
 * genre-detail, playlists, playlist, queue, player, downloads, settings,
 * 404). This file adds the remaining matrix rows that are reachable in the
 * harness, each anchored on a real assertion first — a screenshot of a state
 * nobody checked is decoration, not evidence.
 *
 * Deliberately NOT captured here, because the state does not exist:
 *   - a global "offline" banner (offline is the mutation outbox, covered by
 *     `src/lib/services/__tests__/offline-outbox.test.ts`),
 *   - an empty library (the shim always seeds one library fixture).
 */

test.describe('authenticated evidence', () => {
  test.use({ tauriMock: { authenticated: true } });

  for (const [viewportName, size] of VIEWPORT_LIST) {
    test.describe(`${viewportName} ${size.width}x${size.height}`, () => {
      test('search with no matches renders the empty state', async ({
        page,
        captureScreenshot,
        consoleErrors,
        blockedRequests,
      }) => {
        await page.setViewportSize(size);
        await page.goto('/search');

        await page.getByLabel('Search library').fill('zzzz-no-such-track-zzzz');

        // `role="status"` is the EmptyState root — but the page carries two
        // others (the HTTP banner, a live region), so anchor on the heading.
        await expect(page.getByRole('heading', { name: /^No results for/ })).toBeVisible();

        await captureScreenshot('empty-search', viewportName);
        expectNoAppConsoleErrors(consoleErrors);
        expectNoBlockedRequests(blockedRequests);
      });

      test('an empty queue says so instead of showing an empty list', async ({
        page,
        captureScreenshot,
        consoleErrors,
        blockedRequests,
      }) => {
        await page.setViewportSize(size);
        await page.goto('/queue');

        // A fresh session restores no queue (the shim persists nothing).
        await expect(page.getByText('Queue is empty')).toBeVisible();

        await captureScreenshot('empty-queue', viewportName);
        expectNoAppConsoleErrors(consoleErrors);
        expectNoBlockedRequests(blockedRequests);
      });

      test('vinyl mode: the record turns while playing and stops on pause', async ({
        page,
        captureScreenshot,
        consoleErrors,
        blockedRequests,
      }) => {
        await page.setViewportSize(size);
        // Ticket 26 — vinyl is opt-in; the pref is plain localStorage, so seed
        // it before the first paint rather than driving the settings switch.
        await page.addInitScript(() => {
          localStorage.setItem('resonance.vinyl_mode', 'true');
        });
        await page.goto('/album/al-tidal');

        await page.getByRole('button', { name: 'Play Slow Tide' }).click();
        await page.locator('[aria-label="Open full player"]').first().click();

        const player = page.getByRole('dialog', { name: 'Full player' });
        await expect(player).toBeVisible();
        await expect(player.locator('.vinyl-stage')).toBeVisible();
        await expect(player.locator('.vinyl-stage.vinyl-spinning')).toHaveCount(1);

        await captureScreenshot('vinyl-playing', viewportName);

        await player.getByRole('button', { name: 'Pause' }).click();
        await expect(player.locator('.vinyl-stage.vinyl-spinning')).toHaveCount(0);

        await captureScreenshot('vinyl-paused', viewportName);

        // Same tolerated pair as authenticated-screens: the FullPlayer's
        // ambient-colour sampler requests cover:// in CORS mode, which
        // Chromium refuses (reported defect, see that spec for the analysis).
        const unexpected = appConsoleErrors(consoleErrors).filter(
          (text) => !AMBIENT_COLOR_NOISE.some((pattern) => pattern.test(text)),
        );
        expect(unexpected, 'console errors beyond the reported ambient-colour defect').toEqual([]);
        expectNoBlockedRequests(blockedRequests);
      });

      test('keyboard focus draws a visible ring on the first interactive control', async ({
        page,
        captureScreenshot,
        consoleErrors,
        blockedRequests,
      }) => {
        await page.setViewportSize(size);
        await page.goto('/');
        // No SSR: the DOM only exists once the client bundle boots, and a Tab
        // pressed into an empty body is a no-op (it used to assert BODY here).
        await expect(page.getByRole('link', { name: 'Search' })).toBeVisible();

        // Tab off the document start; the first stop must be a real control
        // (not <body>), and it must carry the focus-visible styling.
        await page.keyboard.press('Tab');
        const focused = await page.evaluate(() => {
          const el = document.activeElement as HTMLElement | null;
          return {
            tag: el?.tagName ?? 'NONE',
            focusVisible: el?.matches(':focus-visible') ?? false,
          };
        });
        expect(focused.tag).not.toBe('NONE');
        expect(focused.tag).not.toBe('BODY');
        expect(focused.focusVisible).toBe(true);

        await captureScreenshot('focus-visible', viewportName);
        expectNoAppConsoleErrors(consoleErrors);
        expectNoBlockedRequests(blockedRequests);
      });
    });
  }
});

test.describe('public evidence', () => {
  test.use({ tauriMock: { authenticated: false } });

  for (const [viewportName, size] of VIEWPORT_LIST) {
    test.describe(`${viewportName} ${size.width}x${size.height}`, () => {
      test('a loopback http:// host gets the cleartext warning', async ({
        page,
        captureScreenshot,
        consoleErrors,
        blockedRequests,
      }) => {
        await page.setViewportSize(size);
        await page.goto('/login');

        await page.getByLabel('Server URL').fill('http://localhost:4533');
        await page.getByLabel('Username').fill('user');
        await page.getByLabel('Password').fill('pass');
        await page.getByRole('button', { name: 'Connect' }).click();

        await expect(page.getByText('Insecure Connection Warning')).toBeVisible();

        await captureScreenshot('http-warning', viewportName);
        expectNoAppConsoleErrors(consoleErrors);
        expectNoBlockedRequests(blockedRequests);
      });
    });
  }
});
