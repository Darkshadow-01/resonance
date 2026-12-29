import { test, expect, type Page } from '@playwright/test';

type RecordedCall = { cmd: string; args?: Record<string, unknown>; offline: boolean };

const FORBIDDEN_OFFLINE_COMMANDS = [
  'search_remote',
  'start_sync',
  'run_delta_sync',
  'get_song',
  'get_album',
  'get_album_fallback',
  'flush_pending_mutations',
  'flush_scrobbles',
  'submit_scrobble',
  'now_playing',
  'star_entity_cmd',
  'set_rating',
  'rename_playlist',
];

async function signInDemo(page: Page): Promise<void> {
  await page.goto('/login');
  await page.getByRole('button', { name: 'Open demo library' }).click();
  await expect(page).toHaveURL('/');
}

async function warmOfflineRoutes(page: Page): Promise<void> {
  const sidebar = page.locator('aside[aria-label="Library navigation"]');

  await page.locator('main a[href="/album/al-tidal"]').first().click();
  await expect(page).toHaveURL(/\/album\/al-tidal$/);
  await expect(page.getByRole('heading', { level: 1, name: 'Tidal Rooms' })).toBeVisible();

  await page.locator('main nav[aria-label="Listen"] a[href="/search"]').click();
  await expect(page).toHaveURL(/\/search$/);
  await expect(
    page.getByRole('heading', { name: 'What are you in the mood for?' }),
  ).toBeVisible();

  await sidebar.locator('nav[aria-label="Main navigation"] a[href="/library"]').click();
  await expect(page.getByRole('heading', { level: 1, name: 'Library' })).toBeVisible();

  await sidebar.locator('nav[aria-label="Your library"] a[href="/playlists"]').click();
  await expect(page).toHaveURL(/\/playlists$/);
  await page.locator('main a[href="/playlist/pl-roadtrip"]').first().click();
  await expect(page.getByRole('heading', { level: 1, name: 'Road Trip Mix' })).toBeVisible();

  await sidebar.locator('nav[aria-label="Your library"] a[href="/downloads"]').click();
  await expect(page.getByRole('heading', { level: 1, name: 'Downloads' })).toBeVisible();

  await sidebar.locator('nav[aria-label="Your library"] a[href="/queue"]').click();
  await expect(page.getByRole('heading', { level: 1, name: 'Queue' })).toBeVisible();

  await sidebar.locator('a[href="/settings"]').click();
  await expect(page.getByRole('heading', { level: 1, name: 'Settings' })).toBeVisible();
  await page.getByRole('checkbox', { name: /Scrobble plays/i }).check();

  await sidebar.locator('nav[aria-label="Main navigation"] a[href="/"]').click();
  await expect(page).toHaveURL('/');
  await expect(page.locator('main a[href="/album/al-tidal"]').first()).toBeVisible();
}

test('offline browse, playback gating, outbox replay and reconnect sync', async ({
  page,
  context,
}) => {
  test.setTimeout(60_000);
  await page.addInitScript(() => {
    const win = window as unknown as {
      __E2E_IPC_CALLS__: Array<{ cmd: string; args?: Record<string, unknown>; offline: boolean }>;
      __E2E_OUTBOX__: Array<Record<string, unknown>>;
      __E2E_SCROBBLES__: Array<Record<string, unknown>>;
      __E2E_REPLAYS__: Array<{ cmd: string; args?: Record<string, unknown> }>;
      __RESONANCE_TEST_WRAPPER__: (
        cmd: string,
        args: Record<string, unknown> | undefined,
        next: () => Promise<unknown>,
      ) => Promise<unknown>;
      __TAURI_INTERNALS__: { invoke: (cmd: string, args?: unknown) => Promise<unknown> };
    };
    win.__E2E_IPC_CALLS__ = [];
    win.__E2E_OUTBOX__ = [];
    win.__E2E_SCROBBLES__ = [];
    win.__E2E_REPLAYS__ = [];

    const entityToReplay = (row: Record<string, unknown>) => {
      const entityType = String(row.entityType ?? '');
      const opType = String(row.opType ?? '');
      const entityId = String(row.entityId ?? '');
      const payload = JSON.parse(String(row.payload ?? '{}')) as Record<string, unknown>;
      if (entityType === 'star_song' || entityType === 'star_album' || entityType === 'star_artist') {
        return {
          cmd: 'star_entity_cmd',
          args: {
            id: entityId,
            entityType: entityType === 'star_song' ? 'track' : entityType.replace('star_', ''),
            star: opType === 'star',
          },
        };
      }
      if (entityType === 'rating_song' || entityType === 'rating_album') {
        return {
          cmd: 'set_rating',
          args: {
            id: entityId,
            entityType: entityType === 'rating_song' ? 'track' : 'album',
            rating: payload.rating,
          },
        };
      }
      if (entityType === 'playlist_update' && opType === 'rename') {
        return {
          cmd: 'rename_playlist',
          args: { playlistId: entityId, name: payload.name },
        };
      }
      return null;
    };

    win.__RESONANCE_TEST_WRAPPER__ = async (cmd, args, next) => {
      const offline = navigator.onLine === false;
      win.__E2E_IPC_CALLS__.push({ cmd, args, offline });

      // Keep the offline scrobble crossing deterministic: seek past 0.1s.
      if (cmd === 'scrobble_threshold') return 0.1;

      if (cmd === 'enqueue_mutation') {
        win.__E2E_OUTBOX__.push({ ...(args ?? {}) });
        return null;
      }
      if (cmd === 'queue_scrobble') {
        win.__E2E_SCROBBLES__.push({ ...(args ?? {}) });
        return null;
      }
      if (cmd === 'flush_pending_mutations') {
        const rows = win.__E2E_OUTBOX__.splice(0);
        for (const row of rows) {
          const replay = entityToReplay(row);
          if (!replay) continue;
          win.__E2E_REPLAYS__.push(replay);
          await win.__TAURI_INTERNALS__.invoke(replay.cmd, replay.args);
        }
        return {
          flushed: rows.length,
          failed: 0,
          dropped: 0,
          droppedPlaylists: 0,
          skipped: 0,
          conflicts: [],
          touchedPlaylists: [],
        };
      }
      if (cmd === 'flush_scrobbles') {
        const rows = win.__E2E_SCROBBLES__.splice(0);
        for (const row of rows) {
          win.__E2E_REPLAYS__.push({ cmd: 'submit_scrobble', args: row });
          await win.__TAURI_INTERNALS__.invoke('submit_scrobble', row);
        }
        return rows.length;
      }
      return await next();
    };
  });

  let offlineStarted = false;
  let cachedCoverOfflineHits = 0;
  const cachedCovers = new Map<string, Buffer>();
  await context.route(/\/_app\/immutable\/assets\/album_.*\.jpg$/, async (route) => {
    const url = route.request().url();
    const cached = cachedCovers.get(url);
    if (cached) {
      if (offlineStarted) cachedCoverOfflineHits += 1;
      await route.fulfill({ status: 200, contentType: 'image/jpeg', body: cached });
      return;
    }
    const response = await route.fetch();
    cachedCovers.set(url, await response.body());
    await route.fulfill({ response });
  });

  await signInDemo(page);
  await warmOfflineRoutes(page);

  const failedOfflineRequests: string[] = [];
  page.on('requestfailed', (request) => {
    if (!offlineStarted) return;
    const url = request.url();
    if (url.startsWith('data:') || url.startsWith('blob:')) return;
    failedOfflineRequests.push(`${request.method()} ${url}`);
  });

  await context.setOffline(true);
  offlineStarted = true;

  const offlineIndicator = page
    .locator('[role="status"]')
    .filter({ hasText: /^\s*Offline\s*$/ });
  await expect(offlineIndicator).toBeVisible();

  // Synced catalog browsable offline; cover art loads without network.
  await expect(page.locator('main a[href="/album/al-tidal"]').first()).toBeVisible();
  await page.locator('main a[href="/album/al-tidal"]').first().click();
  await expect(page).toHaveURL(/\/album\/al-tidal$/);
  await expect(page.getByRole('heading', { level: 1, name: 'Tidal Rooms' })).toBeVisible();
  await expect(page.getByText('Breakwater').first()).toBeVisible();
  await expect(page.getByText('Slow Tide').first()).toBeVisible();
  await expect
    .poll(() =>
      page
        .locator('main img')
        .evaluateAll((imgs) =>
          imgs.some(
            (img) =>
              (img as HTMLImageElement).complete && (img as HTMLImageElement).naturalWidth > 0,
          ),
        ),
    )
    .toBe(true);

  // Search runs against the local Synced catalog only.
  await page.locator('main nav[aria-label="Listen"] a[href="/search"]').click();
  await expect(page).toHaveURL(/\/search$/);
  await page.getByRole('searchbox', { name: 'Search library' }).fill('Breakwater');
  await expect(page.getByText('Breakwater').first()).toBeVisible();

  // Downloads page lists the offline tracks.
  const sidebar = page.locator('aside[aria-label="Library navigation"]');
  await sidebar.locator('nav[aria-label="Your library"] a[href="/downloads"]').click();
  await expect(page.getByRole('heading', { level: 1, name: 'Downloads' })).toBeVisible();
  await expect(page.getByText('Breakwater').first()).toBeVisible();
  await expect(page.getByText('Sodium Light').first()).toBeVisible();

  // Back to the album for playback gating and offline outbox actions.
  await sidebar.locator('nav[aria-label="Main navigation"] a[href="/library"]').click();
  await expect(page.getByRole('heading', { level: 1, name: 'Library' })).toBeVisible();
  await sidebar.locator('nav[aria-label="Main navigation"] a[href="/"]').click();
  await expect(page.locator('main a[href="/album/al-tidal"]').first()).toBeVisible();
  await page.locator('main a[href="/album/al-tidal"]').first().click();
  await expect(page.getByRole('heading', { level: 1, name: 'Tidal Rooms' })).toBeVisible();

  const unavailableSlowTide = page
    .getByText('Unavailable offline', { exact: true })
    .first();
  await expect(unavailableSlowTide).toBeVisible();
  await expect(page.getByRole('button', { name: 'Queue Slow Tide next' })).toBeDisabled();
  await expect(page.getByRole('button', { name: 'Add Slow Tide to queue' })).toBeDisabled();
  await expect(page.getByRole('button', { name: 'Queue Breakwater next' })).toBeEnabled();
  await expect(page.getByRole('button', { name: 'Add Breakwater to queue' })).toBeEnabled();

  // Rating an album still works offline (queued in the outbox).
  await page.getByRole('button', { name: 'Rate Tidal Rooms 4 stars' }).click();

  // Clicking an unavailable row explains why it cannot play.
  await page.getByRole('button', { name: /^Play Slow Tide,/ }).click({ force: true });
  await expect(
    page
      .getByRole('alert')
      .filter({ hasText: 'Slow Tide is not downloaded. Download it while online to play offline.' }),
  ).toBeVisible();

  // Downloaded track plays offline and queues its scrobble offline.
  await page.getByRole('button', { name: /^Play Breakwater,/ }).click();
  await expect(page.getByRole('slider', { name: 'Seek' })).toBeVisible();
  await page.getByRole('slider', { name: 'Seek' }).focus();
  await page.keyboard.press('ArrowRight');
  await expect
    .poll(() => page.evaluate(() => (window as unknown as { __E2E_SCROBBLES__: unknown[] }).__E2E_SCROBBLES__.length))
    .toBe(1);

  // Star offline queues in the outbox.
  await page.getByRole('button', { name: 'Add Slow Tide to favorites' }).click();
  await expect(
    page.getByRole('button', { name: 'Remove Slow Tide from favorites' }),
  ).toBeVisible();

  // Playlist edits queue offline through the outbox.
  await sidebar.locator('a[href="/playlist/pl-roadtrip"]').click();
  await expect(page.getByRole('heading', { level: 1, name: 'Road Trip Mix' })).toBeVisible();
  await expect(page.getByText('Unavailable offline', { exact: true }).first()).toBeVisible();

  // Downloaded playlist track can be queued offline.
  await page.getByRole('button', { name: 'Add Sodium Light to queue' }).click();

  await page.getByRole('button', { name: 'Rename playlist' }).click();
  await page.getByRole('textbox', { name: 'Playlist name' }).fill('Road Trip Offline');
  await page.getByRole('button', { name: 'Save' }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Road Trip Offline' })).toBeVisible();
  await expect(
    page.getByRole('alert').filter({ hasText: 'Playlist change queued' }),
  ).toBeVisible();

  const offlineSnapshot = await page.evaluate(() => {
    const w = window as unknown as {
      __E2E_IPC_CALLS__: RecordedCall[];
      __E2E_OUTBOX__: Array<Record<string, unknown>>;
      __E2E_SCROBBLES__: Array<Record<string, unknown>>;
    };
    return {
      calls: w.__E2E_IPC_CALLS__,
      outbox: w.__E2E_OUTBOX__,
      scrobbles: w.__E2E_SCROBBLES__,
    };
  });

  const offlineCalls = offlineSnapshot.calls.filter((c) => c.offline);
  expect(
    offlineCalls
      .filter((c) => FORBIDDEN_OFFLINE_COMMANDS.includes(c.cmd))
      .map((c) => c.cmd),
  ).toEqual([]);
  expect(offlineCalls.some((c) => c.cmd === 'search_local')).toBe(true);
  expect(offlineCalls.some((c) => c.cmd === 'queue_add')).toBe(true);
  expect(cachedCoverOfflineHits).toBeGreaterThan(0);
  expect(failedOfflineRequests).toEqual([]);

  const outboxEntities = offlineSnapshot.outbox.map(
    (row) => `${String(row.entityType)}:${String(row.opType)}:${String(row.entityId)}`,
  );
  expect(outboxEntities).toContain('star_song:star:tr-tidal-2');
  expect(outboxEntities).toContain('rating_album:set:al-tidal');
  expect(outboxEntities).toContain('playlist_update:rename:pl-roadtrip');
  expect(offlineSnapshot.scrobbles).toHaveLength(1);
  expect(offlineSnapshot.scrobbles[0]?.trackId).toBe('tr-tidal-1');

  // Reconnect: replay outbox + scrobbles once, then delta sync.
  await context.setOffline(false);
  await expect(offlineIndicator).toBeHidden();
  await expect
    .poll(() => page.evaluate(() => (window as unknown as { __E2E_OUTBOX__: unknown[] }).__E2E_OUTBOX__.length))
    .toBe(0);
  await expect
    .poll(() => page.evaluate(() => (window as unknown as { __E2E_REPLAYS__: unknown[] }).__E2E_REPLAYS__.length))
    .toBe(4);
  await expect
    .poll(() =>
      page.evaluate(
        () =>
          (window as unknown as { __E2E_IPC_CALLS__: RecordedCall[] }).__E2E_IPC_CALLS__.filter(
            (c) => c.cmd === 'run_delta_sync',
          ).length,
      ),
    )
    .toBe(1);

  const replays = await page.evaluate(
    () =>
      (window as unknown as { __E2E_REPLAYS__: Array<{ cmd: string; args?: Record<string, unknown> }> })
        .__E2E_REPLAYS__,
  );
  expect(replays).toEqual([
    { cmd: 'set_rating', args: { id: 'al-tidal', entityType: 'album', rating: 4 } },
    { cmd: 'star_entity_cmd', args: { id: 'tr-tidal-2', entityType: 'track', star: true } },
    {
      cmd: 'rename_playlist',
      args: { playlistId: 'pl-roadtrip', name: 'Road Trip Offline' },
    },
    { cmd: 'submit_scrobble', args: expect.objectContaining({ trackId: 'tr-tidal-1' }) },
  ]);

  // A second reconnect must not replay already-drained mutations.
  await context.setOffline(true);
  await expect(offlineIndicator).toBeVisible();
  await context.setOffline(false);
  await expect(offlineIndicator).toBeHidden();
  await expect
    .poll(() =>
      page.evaluate(
        () =>
          (window as unknown as { __E2E_IPC_CALLS__: RecordedCall[] }).__E2E_IPC_CALLS__.filter(
            (c) => c.cmd === 'run_delta_sync',
          ).length,
      ),
    )
    .toBe(2);
  expect(
    await page.evaluate(
      () =>
        (window as unknown as { __E2E_REPLAYS__: unknown[] }).__E2E_REPLAYS__.length,
    ),
  ).toBe(4);
});
