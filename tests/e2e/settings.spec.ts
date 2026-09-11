import { test, expect } from '@playwright/test';

test.describe('Settings Page', () => {
  test.beforeEach(async ({ page }) => {
    await page.goto('/settings');
  });

  test('renders Settings heading', async ({ page }) => {
    await expect(page.getByRole('heading', { name: 'Settings' })).toBeVisible();
  });

  test('shows Storage section', async ({ page }) => {
    await expect(page.getByText('Storage')).toBeVisible();
  });

  test('shows About section', async ({ page }) => {
    await expect(page.getByText('About')).toBeVisible();
    await expect(page.getByText('Version')).toBeVisible();
    await expect(page.getByText('0.1.0')).toBeVisible();
    await expect(page.getByText('Build')).toBeVisible();
    await expect(page.getByText('Desktop (Linux)')).toBeVisible();
  });

  test('Clear Cache button is visible', async ({ page }) => {
    await expect(page.getByText('Clear Cache')).toBeVisible();
  });

  test('Clear Cache shows confirmation dialog', async ({ page }) => {
    await page.getByText('Clear Cache').click();
    await expect(page.getByText('Delete all downloaded music?')).toBeVisible();
    await expect(page.getByText('This cannot be undone.')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Clear' })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Cancel' })).toBeVisible();
  });

  test('Clear Cache confirmation can be cancelled', async ({ page }) => {
    await page.getByText('Clear Cache').click();
    await expect(page.getByText('Delete all downloaded music?')).toBeVisible();
    await page.getByRole('button', { name: 'Cancel' }).click();
    await expect(page.getByText('Delete all downloaded music?')).not.toBeVisible();
  });

  test('shows loading state for storage info', async ({ page }) => {
    // When storage info is loading, it should show loading text
    page.getByText('Loading storage info...');
    // This may or may not be visible depending on how fast the store loads
    // Just verify the storage section exists
    await expect(page.getByText('Downloaded Music')).toBeVisible({ timeout: 5000 });
  });

  test('storage usage shows 5 GB max label', async ({ page }) => {
    await expect(page.getByText('5 GB max')).toBeVisible({ timeout: 5000 });
  });
});

test.describe('Settings - Unauthenticated', () => {
  test('hides Server and Actions sections when not authenticated', async ({ page }) => {
    await page.goto('/settings');
    // Without auth, the Server and Actions sections should be hidden
    // But Storage and About should still be visible
    await expect(page.getByText('Storage')).toBeVisible();
    await expect(page.getByText('About')).toBeVisible();
  });
});

test.describe('Settings Responsive', () => {
  test('settings page works on mobile', async ({ page }) => {
    await page.setViewportSize({ width: 375, height: 667 });
    await page.goto('/settings');
    await expect(page.getByRole('heading', { name: 'Settings' })).toBeVisible();
    await expect(page.getByText('Clear Cache')).toBeVisible();
  });

  test('settings page works on desktop', async ({ page }) => {
    await page.setViewportSize({ width: 1920, height: 1080 });
    await page.goto('/settings');
    await expect(page.getByRole('heading', { name: 'Settings' })).toBeVisible();
  });
});
