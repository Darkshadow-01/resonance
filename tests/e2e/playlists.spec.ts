import { test, expect } from './fixtures/test';

// /playlists is behind the auth gate; the shim seeds two playlists so every
// assertion below measures the real screen instead of a redirect to /login.
test.use({ tauriMock: { authenticated: true } });

test.describe('Playlists Page', () => {
  test.beforeEach(async ({ page }) => {
    await page.goto('/playlists');
  });

  test('renders Playlists heading', async ({ page }) => {
    await expect(page.getByRole('heading', { name: 'Playlists', exact: true })).toBeVisible();
  });

  test('shows Sync button', async ({ page }) => {
    const syncButton = page.getByRole('button', { name: /^Sync/ });
    await expect(syncButton).toBeVisible();
  });

  // STALE (repaired): this used to sleep 1000ms and then assert
  // `(emptyState || firstPlaylistLink).isVisible()` — a tautology that passed
  // only when the page had finished rendering, and measured neither branch on
  // purpose ("Loading spinner should appear briefly / After loading, should
  // show either playlists or empty state"). The shim makes the data
  // deterministic, so the test now waits on the condition itself and asserts
  // the seeded playlists it is entitled to expect.
  test('loads the seeded playlists without a loading stall', async ({ page }) => {
    // Cards, not the sidebar's library links: the card's accessible name carries
    // the row meta, so the two surfaces cannot satisfy each other's assertion.
    await expect(page.getByRole('link', { name: /^Road Trip Mix \d+ track/ })).toBeVisible();
    await expect(page.getByRole('link', { name: /^Late Night Focus \d+ track/ })).toBeVisible();
  });

  // STALE (repaired): the premise "no playlists" contradicts the fixture-owned
  // library (the old body hedged with `hasEmpty || hasPlaylists`, which is
  // true for every possible render). With owned data the only honest assertion
  // is: the seeded rows are there and the empty state is not.
  test('shows the seeded playlists instead of the empty state', async ({ page }) => {
    await expect(page.locator('#main-content [href^="/playlist/"]')).toHaveCount(2);
    await expect(page.getByText('No playlists found')).toHaveCount(0);
  });

  // TITLE CORRECTED (assertion unchanged): the body has always been
  // `toBeVisible()` + `not.toBeDisabled()` — it never entered a syncing state,
  // so "disabled while syncing" was a title the test did not implement. The
  // name now matches what is actually verified. (A true disabled-while-syncing
  // test needs a sync whose completion the shim can delay deterministically;
  // that is a fixture gap, not something to paper over with a sleep.)
  test('sync button is enabled when idle', async ({ page }) => {
    const syncButton = page.getByRole('button', { name: /^Sync/ });
    await expect(syncButton).toBeVisible();
    await expect(syncButton).not.toBeDisabled();
  });
});

test.describe('Playlists Responsive', () => {
  test.use({ tauriMock: { authenticated: true } });

  test('playlists page works on mobile', async ({ page }) => {
    await page.setViewportSize({ width: 375, height: 667 });
    await page.goto('/playlists');
    await expect(page.getByRole('heading', { name: 'Playlists', exact: true })).toBeVisible();
    await expect(page.getByRole('link', { name: /^Road Trip Mix \d+ track/ })).toBeVisible();
  });

  test('playlists page works on desktop', async ({ page }) => {
    await page.setViewportSize({ width: 1920, height: 1080 });
    await page.goto('/playlists');
    await expect(page.getByRole('heading', { name: 'Playlists', exact: true })).toBeVisible();
    await expect(page.getByRole('link', { name: /^Road Trip Mix \d+ track/ })).toBeVisible();
  });
});
