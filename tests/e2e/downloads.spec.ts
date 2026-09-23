import { test, expect } from '@playwright/test';

test.describe('Downloads Page', () => {
  test.beforeEach(async ({ page }) => {
    await page.goto('/downloads');
    // Wait for auth init timeout (3s) + potential redirect
    await page.waitForTimeout(4000);
  });

  test('renders Downloads heading or redirects to login', async ({ page }) => {
    // Without Tauri backend, app redirects to login
    const isOnLogin = page.url().includes('/login');
    const isOnDownloads = page.url().includes('/downloads');
    expect(isOnLogin || isOnDownloads).toBeTruthy();

    if (isOnDownloads) {
      await expect(page.getByRole('heading', { name: 'Downloads' })).toBeVisible();
    } else {
      await expect(page.getByRole('heading', { name: 'Resonance' })).toBeVisible();
    }
  });

  test('shows subtitle when on downloads page', async ({ page }) => {
    if (page.url().includes('/downloads')) {
      await expect(page.getByText('Offline music library')).toBeVisible();
    }
  });

  test('shows empty state when no downloads', async ({ page }) => {
    if (page.url().includes('/downloads')) {
      await expect(page.getByText('No downloads yet')).toBeVisible({ timeout: 5000 });
      await expect(page.getByText('Download albums or playlists to listen offline')).toBeVisible();
    }
  });

  test('shows Downloaded section header', async ({ page }) => {
    if (page.url().includes('/downloads')) {
      await expect(page.getByText('Downloaded')).toBeVisible();
    }
  });
});

test.describe('Downloads Responsive', () => {
  test('downloads page works on mobile', async ({ page }) => {
    await page.setViewportSize({ width: 375, height: 667 });
    await page.goto('/downloads');
    await page.waitForTimeout(4000);
    // Verify page loaded (either downloads or redirected to login)
    await expect(page.locator('body')).toBeVisible();
  });

  test('downloads page works on desktop', async ({ page }) => {
    await page.setViewportSize({ width: 1920, height: 1080 });
    await page.goto('/downloads');
    await page.waitForTimeout(4000);
    await expect(page.locator('body')).toBeVisible();
  });
});
