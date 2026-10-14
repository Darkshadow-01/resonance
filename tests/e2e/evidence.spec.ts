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
 *
 * Two harness behaviours this file depends on (both added for ticket 45):
 *   - `tauriMock.syncNeverCompletes` makes `start_sync` report progress and
 *     then hang, so a sync in flight can be photographed;
 *   - the shim models the native-audio plugin's state Channel, because below
 *     768px the layout swaps `<audio>` for that plugin — without it every
 *     phone playback shot shows a paused player.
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

      test('the player stays collapsed in the mini bar until asked to expand', async ({
        page,
        captureScreenshot,
        consoleErrors,
        blockedRequests,
      }) => {
        await page.setViewportSize(size);
        await page.goto('/album/al-tidal');
        await page.getByRole('button', { name: 'Play Slow Tide' }).click();

        // The mini bar owns transport; the full player must not be open yet.
        const expandControl = page.locator('[aria-label="Open full player"]').first();
        await expect(expandControl).toBeVisible();
        await expect(page.getByRole('dialog', { name: 'Full player' })).toHaveCount(0);
        await expect(page.getByRole('button', { name: 'Pause' }).first()).toBeVisible();

        await captureScreenshot('player-collapsed', viewportName);
        expectNoAppConsoleErrors(consoleErrors);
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
        // Anchor on the greeting (not a nav link): the home page also renders
        // the orientation card, whose "Try search." link makes a substring
        // `name: 'Search'` resolve to two elements.
        await expect(
          page.getByRole('heading', { level: 1, name: /Good (morning|afternoon|evening)/ }),
        ).toBeVisible();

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

test.describe('sync in flight (evidence)', () => {
  // The shim's `start_sync` emits two albums-phase events and then never
  // resolves — the run stays open long enough to photograph (ticket 45).
  test.use({ tauriMock: { authenticated: true, syncNeverCompletes: true } });

  for (const [viewportName, size] of VIEWPORT_LIST) {
    test.describe(`${viewportName} ${size.width}x${size.height}`, () => {
      test('a full resync shows live phase copy while it is still running', async ({
        page,
        captureScreenshot,
        consoleErrors,
        blockedRequests,
      }) => {
        await page.setViewportSize(size);
        await page.goto('/');
        await expect(page.getByRole('heading', { level: 1 })).toBeVisible();

        // The only user path that calls `start_sync`: Ctrl+K → "Full resync".
        await page.keyboard.press('Control+K');
        const palette = page.getByRole('dialog', { name: 'Command palette' });
        await expect(palette).toBeVisible();
        await palette.getByLabel('Type a command').fill('Full resync');
        await palette.getByRole('option', { name: 'Full resync' }).click();

        const bar = page.getByRole('progressbar', { name: 'Sync progress' });
        await expect(bar).toBeVisible();
        await expect(page.getByText('Syncing albums...')).toBeVisible();
        // The second shim event (240/500) — the bar is still *in progress*.
        await expect(page.getByText('240 of 500 albums')).toBeVisible();
        await expect(bar).toHaveAttribute('aria-valuenow', '48');
        await expect(page.getByRole('button', { name: 'Cancel sync' })).toBeVisible();

        await captureScreenshot('sync-progress', viewportName);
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

  // §13 asks for the landing at 390 / 768 / 1024 / desktop. The two gallery
  // specs cover 390 and 1280; the intermediate breakpoints are shot here,
  // where the hero layout actually changes (two-column → stacked nav).
  const BREAKPOINTS: Array<{ name: string; width: number; height: number }> = [
    { name: 'landing-768x1024', width: 768, height: 1024 },
    { name: 'landing-1024x768', width: 1024, height: 768 },
  ];

  for (const bp of BREAKPOINTS) {
    test(`landing renders at the ${bp.name} breakpoint`, async ({
      page,
      captureEvidence,
      consoleErrors,
      blockedRequests,
    }) => {
      await page.setViewportSize({ width: bp.width, height: bp.height });
      await page.goto('/');

      await expect(page.getByRole('heading', { level: 1, name: /Your library/ })).toBeVisible();
      await expect(page.getByRole('link', { name: 'Connect your server' }).first()).toBeVisible();

      await captureEvidence(bp.name);
      expectNoAppConsoleErrors(consoleErrors);
      expectNoBlockedRequests(blockedRequests);
    });
  }
});
