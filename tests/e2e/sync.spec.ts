import { test, expect } from '@playwright/test';

test.describe('Library Sync', () => {
  test('sync button exists on home page (requires running Subsonic server)', async ({ page }) => {
    await page.goto('/login');

    const serverUrl = process.env.E2E_SERVER_URL;
    const username = process.env.E2E_USERNAME;
    const password = process.env.E2E_PASSWORD;

    if (!serverUrl || !username || !password) {
      test.skip(true, 'Set E2E_SERVER_URL, E2E_USERNAME, E2E_PASSWORD to run this test');
      return;
    }

    await page.fill('input[id="serverUrl"]', serverUrl);
    await page.fill('input[id="username"]', username);
    await page.fill('input[id="password"]', password);
    await page.click('button[type="submit"]');

    const connectAnyway = page.locator('button:has-text("Connect Anyway")');
    if (await connectAnyway.isVisible({ timeout: 2000 }).catch(() => false)) {
      await connectAnyway.click();
    }

    await page.waitForURL('/', { timeout: 15000 });
    const syncButton = page.locator('button:has-text("Sync")');
    await expect(syncButton).toBeVisible();
  });
});
