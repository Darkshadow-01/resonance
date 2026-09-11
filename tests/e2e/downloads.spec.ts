import { test, expect } from '@playwright/test';

test.describe('Downloads Page', () => {
  test.beforeEach(async ({ page }) => {
    await page.goto('/downloads');
  });

  test('renders Downloads heading', async ({ page }) => {
    await expect(page.getByRole('heading', { name: 'Downloads' })).toBeVisible();
  });

  test('shows subtitle', async ({ page }) => {
    await expect(page.getByText('Offline music library')).toBeVisible();
  });

  test('shows empty state when no downloads', async ({ page }) => {
    await expect(page.getByText('No downloads yet')).toBeVisible({ timeout: 5000 });
    await expect(page.getByText('Download albums or playlists to listen offline')).toBeVisible();
  });

  test('shows Downloaded section header', async ({ page }) => {
    await expect(page.getByText('Downloaded')).toBeVisible();
  });
});

test.describe('Downloads Responsive', () => {
  test('downloads page works on mobile', async ({ page }) => {
    await page.setViewportSize({ width: 375, height: 667 });
    await page.goto('/downloads');
    await expect(page.getByRole('heading', { name: 'Downloads' })).toBeVisible();
  });

  test('downloads page works on desktop', async ({ page }) => {
    await page.setViewportSize({ width: 1920, height: 1080 });
    await page.goto('/downloads');
    await expect(page.getByRole('heading', { name: 'Downloads' })).toBeVisible();
  });
});
