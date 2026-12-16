import { test, expect } from './fixtures/test';

// /settings is behind the auth gate, so each suite seeds (or deliberately does
// not seed) the demo server for itself.
test.describe('Settings Page', () => {
  test.use({ tauriMock: { authenticated: true } });

  test.beforeEach(async ({ page }) => {
    await page.goto('/settings');
  });

  test('renders Settings heading', async ({ page }) => {
    await expect(page.getByRole('heading', { name: 'Settings', exact: true })).toBeVisible();
  });

  test('shows Storage section', async ({ page }) => {
    await expect(page.getByText('Storage')).toBeVisible();
  });

  // `0.1.0` needs `exact`: the sidebar's "Resonance v0.1.0 · Audiophile"
  // also contains it (strict-mode violation otherwise).
  test('shows About section', async ({ page }) => {
    await expect(page.getByText('About')).toBeVisible();
    await expect(page.getByText('Version')).toBeVisible();
    await expect(page.getByText('0.1.0', { exact: true })).toBeVisible();
    await expect(page.getByText('Build')).toBeVisible();
    await expect(page.getByText('Desktop (Linux)')).toBeVisible();
  });

  test('Clear Cache button is visible', async ({ page }) => {
    await expect(page.getByText('Clear Cache')).toBeVisible();
  });

  // Both strings live in the same `<p>` (src/routes/settings/+page.svelte:503),
  // so substring matching finds them; the buttons need `exact` because the
  // confirm button "Clear" is a prefix of the "Clear Cache" button.
  test('Clear Cache shows confirmation dialog', async ({ page }) => {
    await page.getByText('Clear Cache').click();
    await expect(page.getByText('Delete all downloaded music?')).toBeVisible();
    await expect(page.getByText('This cannot be undone.')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Clear', exact: true })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Cancel', exact: true })).toBeVisible();
  });

  test('Clear Cache confirmation can be cancelled', async ({ page }) => {
    await page.getByText('Clear Cache').click();
    await expect(page.getByText('Delete all downloaded music?')).toBeVisible();
    await page.getByRole('button', { name: 'Cancel', exact: true }).click();
    await expect(page.getByText('Delete all downloaded music?')).not.toBeVisible();
  });

  // STALE (repaired): the old body was a dead statement — `page.getByText(…)`
  // with no `await`/assertion — plus a comment conceding "This may or may not
  // be visible depending on how fast the store loads", so the test only ever
  // checked that *something* rendered. With fixture-owned data the storage
  // gauge is deterministic: assert the real totals it must show.
  test('shows the seeded storage totals', async ({ page }) => {
    await expect(page.getByText('Downloaded Music')).toBeVisible();
    // 5 MiB + 7 MiB of seeded downloads → formatBytes → "12 MB".
    await expect(page.getByText('12 MB', { exact: true })).toBeVisible();
    await expect(page.getByText('2 tracks')).toBeVisible();
  });

  test('storage usage shows 5 GB max label', async ({ page }) => {
    await expect(page.getByText('5 GB max')).toBeVisible({ timeout: 5000 });
  });

  // Review: the default downloads directory is an application *cache* path, so
  // the row must name the folder actually in use and state the consequence a
  // user cannot see from a path (`--workspace`-style caches get cleared).
  test('names the downloads folder and warns that the default is a cache', async ({ page }) => {
    await expect(page.getByText('Downloads folder')).toBeVisible();
    await expect(page.getByLabel('Folder', { exact: true })).toHaveValue(
      '/home/user/.cache/resonance/downloads',
    );
    await expect(
      page.getByText(/cache folder, which your system may clear automatically/),
    ).toBeVisible();
  });

  // The override must be adoptable, must immediately change the stated
  // consequence (now "no backup"), and must be reversible.
  test('adopting a folder states the backup caveat and can be undone', async ({ page }) => {
    const input = page.getByLabel('Folder', { exact: true });
    await input.fill('/home/user/Music/resonance');
    await page.getByRole('button', { name: 'Save folder' }).click();

    await expect(page.getByText('New downloads will be saved there.')).toBeVisible();
    await expect(input).toHaveValue('/home/user/Music/resonance');
    await expect(page.getByText(/no backup is made of it/)).toBeVisible();

    await page.getByRole('button', { name: 'Use default' }).click();
    await expect(page.getByText('Back to the default folder.')).toBeVisible();
    await expect(input).toHaveValue('/home/user/.cache/resonance/downloads');
  });
});

// STALE (repaired): this used to expect /settings to render partially while
// signed out. The layout gate (src/routes/+layout.svelte:52-53) now sends every
// protected route that isn't `/`, `/login` or another public page to /login —
// verified for /downloads, /search, /settings and /playlists alike. The premise
// ("the page is reachable unauthenticated") is gone, so the test now pins the
// contract that replaced it: signed-out visitors never see the settings screen
// at all.
test.describe('Settings - Unauthenticated', () => {
  test.use({ tauriMock: { authenticated: false } });

  test('bounces signed-out visitors to login instead of rendering', async ({ page }) => {
    await page.goto('/settings');
    await expect(page).toHaveURL(/\/login/);
    await expect(page.getByText('Storage')).not.toBeVisible();
    await expect(page.getByText('About')).not.toBeVisible();
  });
});

test.describe('Settings Responsive', () => {
  test.use({ tauriMock: { authenticated: true } });

  test('settings page works on mobile', async ({ page }) => {
    await page.setViewportSize({ width: 375, height: 667 });
    await page.goto('/settings');
    await expect(page.getByRole('heading', { name: 'Settings', exact: true })).toBeVisible();
    await expect(page.getByText('Clear Cache')).toBeVisible();
  });

  test('settings page works on desktop', async ({ page }) => {
    await page.setViewportSize({ width: 1920, height: 1080 });
    await page.goto('/settings');
    await expect(page.getByRole('heading', { name: 'Settings', exact: true })).toBeVisible();
  });
});
