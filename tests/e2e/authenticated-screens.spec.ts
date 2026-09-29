import {
  VIEWPORT_LIST,
  appConsoleErrors,
  expect,
  expectNoAppConsoleErrors,
  expectNoBlockedRequests,
  test,
} from './fixtures/test';

/**
 * Every screen behind the auth gate, at desktop 1280x720 and phone 390x844.
 *
 * State is seeded through the Tauri shim (secure storage → demo server →
 * library fixtures), never through the UI, so each test starts from the same
 * known library and siblings can't inherit each other's edits.
 */
test.use({ tauriMock: { authenticated: true } });

for (const [viewportName, size] of VIEWPORT_LIST) {
  test.describe(`${viewportName} ${size.width}x${size.height}`, () => {
    test('home shows the greeting, shelf tabs and the seeded library', async ({
      page,
      captureScreenshot,
      consoleErrors,
      blockedRequests,
    }) => {
      await page.setViewportSize(size);
      await page.goto('/');

      await expect(page.getByRole('heading', { level: 1 })).toHaveText(
        /Good (morning|afternoon|evening)/,
      );
      await expect(page.getByRole('tab', { name: 'Home' })).toHaveAttribute(
        'aria-selected',
        'true',
      );
      await expect(page.getByRole('tab', { name: 'Albums' })).toBeVisible();
      await expect(page.getByRole('heading', { name: 'Recently Added' })).toBeVisible();
      // The seeded album is deliberately on several shelves (Recently Added,
      // Recently Played, Most Played, Random, Favorites) — assert it renders
      // somewhere rather than pinning the shelf composition.
      await expect(
        page.getByRole('link', { name: 'Open album Tidal Rooms by Aurora Vale' }).first(),
      ).toBeVisible();
      await expect(page.getByRole('heading', { name: 'Artists' })).toBeVisible();
      // Artist cards carry the album count in the accessible name
      // ("Aurora Vale 2 albums"); anchor the match so album links that merely
      // *mention* the artist ("Open album Tidal Rooms by Aurora Vale") don't
      // satisfy it.
      await expect(page.getByRole('link', { name: /^Aurora Vale/ })).toBeVisible();

      await captureScreenshot('home', viewportName);
      expectNoAppConsoleErrors(consoleErrors);
      expectNoBlockedRequests(blockedRequests);
    });

    test('search filters the seeded library and renders results', async ({
      page,
      captureScreenshot,
      consoleErrors,
      blockedRequests,
    }) => {
      await page.setViewportSize(size);
      await page.goto('/search');

      // `exact` — "Search your library" is a second heading containing "Search".
      await expect(page.getByRole('heading', { name: 'Search', exact: true })).toBeVisible();
      const input = page.getByLabel('Search library');
      await expect(input).toHaveAttribute('placeholder', 'Artists, albums, tracks...');
      await expect(page.getByText('Search your library')).toBeVisible();

      await input.fill('harbor');

      // Search renders its own row markup (not `AlbumCard`), so these links
      // have no `aria-label` — their accessible name is the row text.
      await expect(page.getByRole('link', { name: /^Harbor Lights/ })).toBeVisible();
      await expect(page.getByRole('link', { name: /Neon Harbor \d+ album/ })).toBeVisible();
      await expect(page.getByRole('button', { name: 'Play Sodium Light' })).toBeVisible();

      await captureScreenshot('search', viewportName);
      expectNoAppConsoleErrors(consoleErrors);
      expectNoBlockedRequests(blockedRequests);
    });

    test('browse lists genres and years as chip groups', async ({
      page,
      captureScreenshot,
      consoleErrors,
      blockedRequests,
    }) => {
      await page.setViewportSize(size);
      await page.goto('/genres');

      await expect(page.getByRole('heading', { name: 'Browse' })).toBeVisible();
      const genreChips = page.getByRole('group', { name: 'Genre chips' });
      await expect(genreChips).toBeVisible();
      await expect(genreChips.getByRole('link', { name: 'Jazz' })).toBeVisible();
      await expect(page.getByRole('group', { name: 'Years' })).toBeVisible();

      await captureScreenshot('browse', viewportName);
      expectNoAppConsoleErrors(consoleErrors);
      expectNoBlockedRequests(blockedRequests);
    });

    test('genre detail lists that genre\u2019s albums', async ({
      page,
      captureScreenshot,
      consoleErrors,
      blockedRequests,
    }) => {
      await page.setViewportSize(size);
      await page.goto('/genres/Jazz');

      await expect(page.getByRole('heading', { name: 'Jazz', exact: true })).toBeVisible();
      await expect(
        page.getByRole('link', { name: 'Open album Harbor Lights by Neon Harbor' }),
      ).toBeVisible();
      await expect(
        page.getByRole('link', { name: 'Open album Midnight Ferry by Neon Harbor' }),
      ).toBeVisible();
      await expect(
        page.getByRole('link', { name: 'Open album Tidal Rooms by Aurora Vale' }),
      ).toHaveCount(0);

      await captureScreenshot('genre-detail', viewportName);
      expectNoAppConsoleErrors(consoleErrors);
      expectNoBlockedRequests(blockedRequests);
    });

    test('album page shows art, metadata and the track list', async ({
      page,
      captureScreenshot,
      consoleErrors,
      blockedRequests,
    }) => {
      await page.setViewportSize(size);
      await page.goto('/album/al-tidal');

      await expect(page.getByRole('heading', { name: 'Tidal Rooms', exact: true })).toBeVisible();
      // `exact` — "Shuffle play album" contains "Play album" as a substring.
      await expect(page.getByRole('button', { name: 'Play album', exact: true })).toBeVisible();
      await expect(page.getByRole('button', { name: 'Shuffle play album' })).toBeVisible();
      await expect(page.getByRole('button', { name: 'Play Breakwater' })).toBeVisible();
      await expect(page.getByRole('button', { name: 'Play Tidal Rooms' }).first()).toBeVisible();

      // The cover came back from the `cover://` route, not from a broken image.
      const coverWidths = await page
        .locator('img[alt="Tidal Rooms"]')
        .evaluateAll((images: HTMLImageElement[]) => images.map((image) => image.naturalWidth));
      expect(coverWidths.length, 'album artwork rendered').toBeGreaterThan(0);
      expect(
        coverWidths.every((width) => width > 0),
        'artwork decoded',
      ).toBe(true);

      await captureScreenshot('album', viewportName);
      expectNoAppConsoleErrors(consoleErrors);
      expectNoBlockedRequests(blockedRequests);
    });

    test('artist page shows the hero, bio and discography', async ({
      page,
      captureScreenshot,
      consoleErrors,
      blockedRequests,
    }) => {
      await page.setViewportSize(size);
      await page.goto('/artist/ar-aurora');

      await expect(page.getByRole('heading', { name: 'Aurora Vale', exact: true })).toBeVisible();
      await expect(
        page.getByText(
          'Aurora Vale records slow-burning electronic music between two coastal towns.',
        ),
      ).toBeVisible();
      await expect(
        page.getByRole('link', { name: 'Open album Tidal Rooms by Aurora Vale' }),
      ).toBeVisible();
      await expect(
        page.getByRole('link', { name: 'Open album Glass Hours by Aurora Vale' }),
      ).toBeVisible();

      await captureScreenshot('artist', viewportName);
      expectNoAppConsoleErrors(consoleErrors);
      expectNoBlockedRequests(blockedRequests);
    });

    test('playlists lists the seeded playlists with a sync action', async ({
      page,
      captureScreenshot,
      consoleErrors,
      blockedRequests,
    }) => {
      await page.setViewportSize(size);
      await page.goto('/playlists');

      await expect(page.getByRole('heading', { name: 'Playlists', exact: true })).toBeVisible();
      await expect(page.getByRole('button', { name: 'Sync' })).toBeVisible();
      await expect(page.getByRole('link', { name: /Road Trip Mix/ })).toBeVisible();
      await expect(page.getByRole('link', { name: /Late Night Focus/ })).toBeVisible();

      await captureScreenshot('playlists', viewportName);
      expectNoAppConsoleErrors(consoleErrors);
      expectNoBlockedRequests(blockedRequests);
    });

    test('playlist detail shows the playlist and its tracks', async ({
      page,
      captureScreenshot,
      consoleErrors,
      blockedRequests,
    }) => {
      await page.setViewportSize(size);
      await page.goto('/playlist/pl-roadtrip');

      await expect(page.getByRole('heading', { name: 'Road Trip Mix', exact: true })).toBeVisible();
      await expect(page.getByRole('button', { name: 'Play Breakwater' })).toBeVisible();
      await expect(page.getByRole('button', { name: 'Play Sodium Light' })).toBeVisible();
      await expect(page.getByRole('button', { name: 'Play Bloom' })).toBeVisible();

      await captureScreenshot('playlist', viewportName);
      expectNoAppConsoleErrors(consoleErrors);
      expectNoBlockedRequests(blockedRequests);
    });

    test('downloads shows the offline library and its storage totals', async ({
      page,
      captureScreenshot,
      consoleErrors,
      blockedRequests,
    }) => {
      await page.setViewportSize(size);
      await page.goto('/downloads');

      await expect(page.getByRole('heading', { name: 'Downloads', exact: true })).toBeVisible();
      await expect(page.getByText('Offline music library')).toBeVisible();
      await expect(page.getByRole('heading', { name: 'Downloaded', exact: true })).toBeVisible();
      await expect(page.getByText('2 tracks')).toBeVisible();
      await expect(
        page.getByRole('list', { name: 'Downloaded tracks' }).getByRole('listitem'),
      ).toHaveCount(2);
      await expect(page.getByText('Breakwater')).toBeVisible();

      await captureScreenshot('downloads', viewportName);
      expectNoAppConsoleErrors(consoleErrors);
      expectNoBlockedRequests(blockedRequests);
    });

    test('settings shows the active server, storage gauge and about block', async ({
      page,
      captureScreenshot,
      consoleErrors,
      blockedRequests,
    }) => {
      await page.setViewportSize(size);
      await page.goto('/settings');

      await expect(page.getByRole('heading', { name: 'Settings', exact: true })).toBeVisible();
      await expect(page.getByRole('heading', { name: 'Server' })).toBeVisible();
      await expect(page.getByText('http://127.0.0.1:4533', { exact: true })).toBeVisible();
      await expect(page.getByRole('button', { name: 'Sign Out' })).toBeVisible();
      await expect(page.getByText('Downloaded Music')).toBeVisible();
      await expect(page.getByText('5 GB max')).toBeVisible();
      await expect(page.getByRole('progressbar', { name: 'Storage usage' })).toBeVisible();
      // 12 MiB of seeded downloads → formatBytes → "12 MB".
      await expect(page.getByText('12 MB', { exact: true })).toBeVisible();
      await expect(page.getByRole('heading', { name: 'About' })).toBeVisible();
      // `exact` — the sidebar's "Resonance v0.1.0 · Audiophile" also contains it.
      await expect(page.getByText('0.1.0', { exact: true })).toBeVisible();

      await captureScreenshot('settings', viewportName);
      expectNoAppConsoleErrors(consoleErrors);
      expectNoBlockedRequests(blockedRequests);
    });

    test('playing a track opens a working player with a queue', async ({
      page,
      captureScreenshot,
      consoleErrors,
      blockedRequests,
    }) => {
      await page.setViewportSize(size);
      await page.goto('/album/al-tidal');

      // Own the playback journey: click the row like a user, assert the state
      // that follows. The stream request is stubbed by the network policy, so
      // playback actually starts (the `<audio>` element reaches readyState 4).
      await page.getByRole('button', { name: 'Play Slow Tide' }).click();

      // The mini player bar is `position: fixed` *inside* the "Open full
      // player" button, so the button itself measures 1280x0 and Playwright
      // (rightly) won't click a zero-height box. Click the bar a user sees;
      // the click bubbles to the labelled button, exactly as it does for a
      // pointer. Scoped through the button's accessible name rather than a bare
      // positional guess.
      const miniPlayerBar = page.locator('[aria-label="Open full player"] > div').first();
      await expect(miniPlayerBar).toBeVisible();
      await miniPlayerBar.click({ position: { x: 60, y: 30 } });

      const player = page.getByRole('dialog', { name: 'Full player' });
      await expect(player).toBeVisible();
      await expect(player.getByRole('heading', { name: 'Slow Tide', exact: true })).toBeVisible();

      await captureScreenshot('player', viewportName);

      await page.getByRole('button', { name: 'Show queue' }).click();
      const queue = player.getByRole('list', { name: 'Queue' });
      await expect(queue).toBeVisible();
      await expect(queue.getByText('Slow Tide')).toBeVisible();

      await captureScreenshot('queue', viewportName);

      // KNOWN DEFECT (reported, not fixed here — `src/` is off-limits): the
      // FullPlayer samples the cover for its ambient colour with
      // `crossOrigin='anonymous'` (src/lib/utils/ambient_color.ts:9), but
      // Chromium rejects every CORS-mode request to `cover://` at its scheme
      // allowlist — verified by adding `Access-Control-Allow-Origin: *` to the
      // fulfilled response, which changed nothing, so the request never reaches
      // a handler. The Rust cover protocol (src-tauri/src/lib.rs:68-138) sends
      // no ACAO header either, so `extractAmbientColor()` can never succeed and
      // the feature always degrades to the blur-only background. Tolerate
      // exactly those two messages; every other console error still fails.
      const KNOWN_AMBIENT_COLOR_DEFECT = [
        /blocked by CORS policy: Cross origin requests are only supported for protocol schemes/,
        /Failed to load resource: net::ERR_FAILED/,
      ];
      const unexpected = appConsoleErrors(consoleErrors).filter(
        (text) => !KNOWN_AMBIENT_COLOR_DEFECT.some((pattern) => pattern.test(text)),
      );
      expect(unexpected, 'console errors beyond the reported ambient-colour defect').toEqual([]);
      expectNoBlockedRequests(blockedRequests);
    });
  });
}
