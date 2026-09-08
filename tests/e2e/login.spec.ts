import { test, expect } from '@playwright/test';

test.describe('Login Flow', () => {
  test('shows login form with correct fields', async ({ page }) => {
    await page.goto('/login');
    await expect(page.locator('input[id="serverUrl"]')).toBeVisible();
    await expect(page.locator('input[id="username"]')).toBeVisible();
    await expect(page.locator('input[id="password"]')).toBeVisible();
    await expect(page.locator('button[type="submit"]')).toContainText('Connect');
  });

  test('validates URL protocol', async ({ page }) => {
    await page.goto('/login');
    await page.fill('input[id="serverUrl"]', 'ftp://example.com');
    await page.fill('input[id="username"]', 'demo');
    await page.fill('input[id="password"]', 'demo');
    await page.click('button[type="submit"]');
    await expect(page.locator('text=https:// or http://')).toBeVisible({ timeout: 10000 });
  });

  test('shows HTTP warning for insecure connections', async ({ page }) => {
    await page.goto('/login');
    await page.fill('input[id="serverUrl"]', 'http://localhost:4533');
    await page.fill('input[id="username"]', 'demo');
    await page.fill('input[id="password"]', 'demo');
    await page.click('button[type="submit"]');
    await expect(page.locator('text=Insecure Connection Warning')).toBeVisible({ timeout: 10000 });
    await expect(page.locator('button:has-text("Connect Anyway")')).toBeVisible();
    await expect(page.locator('button:has-text("Go Back")')).toBeVisible();
  });
});
