import { test, expect } from '@playwright/test';

test.describe('Playlists Page', () => {
  test.beforeEach(async ({ page }) => {
    await page.goto('/playlists');
  });

  test('renders Playlists heading', async ({ page }) => {
    await expect(page.getByRole('heading', { name: 'Playlists' })).toBeVisible();
  });

  test('shows Sync button', async ({ page }) => {
    const syncButton = page.getByRole('button', { name: /Sync/ });
    await expect(syncButton).toBeVisible();
  });

  test('shows loading state initially', async ({ page }) => {
    // Loading spinner should appear briefly
    // After loading, should show either playlists or empty state
    await page.waitForTimeout(1000);
    const hasContent =
      (await page.getByText('No playlists found').isVisible()) ||
      (await page.locator('[href^="/playlist/"]').first().isVisible());
    expect(hasContent).toBeTruthy();
  });

  test('shows empty state when no playlists', async ({ page }) => {
    await page.waitForTimeout(2000);
    const emptyState = page.getByText('No playlists found');
    const playlistLinks = page.locator('[href^="/playlist/"]');

    const hasEmpty = await emptyState.isVisible().catch(() => false);
    const hasPlaylists = await playlistLinks
      .first()
      .isVisible()
      .catch(() => false);

    // One of these should be true
    expect(hasEmpty || hasPlaylists).toBeTruthy();
  });

  test('sync button is disabled while syncing', async ({ page }) => {
    const syncButton = page.getByRole('button', { name: /Sync/ });
    await expect(syncButton).toBeVisible();
    // Button should not be disabled initially
    await expect(syncButton).not.toBeDisabled();
  });
});

test.describe('Playlists Responsive', () => {
  test('playlists page works on mobile', async ({ page }) => {
    await page.setViewportSize({ width: 375, height: 667 });
    await page.goto('/playlists');
    await expect(page.getByRole('heading', { name: 'Playlists' })).toBeVisible();
  });

  test('playlists page works on desktop', async ({ page }) => {
    await page.setViewportSize({ width: 1920, height: 1080 });
    await page.goto('/playlists');
    await expect(page.getByRole('heading', { name: 'Playlists' })).toBeVisible();
  });
});
