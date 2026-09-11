import { test, expect } from '@playwright/test';

test.describe('Search Page', () => {
  test.beforeEach(async ({ page }) => {
    await page.goto('/search');
  });

  test('renders search input with placeholder', async ({ page }) => {
    const searchInput = page.getByPlaceholder('Artists, albums, tracks…');
    await expect(searchInput).toBeVisible();
  });

  test('search input has correct aria-label', async ({ page }) => {
    const searchInput = page.getByLabel('Search library');
    await expect(searchInput).toBeVisible();
  });

  test('shows empty state when no query', async ({ page }) => {
    await expect(page.getByText('Search your library')).toBeVisible();
    await expect(page.getByText('Artists, albums, tracks, genres')).toBeVisible();
  });

  test('search input is focused on page load', async ({ page }) => {
    const searchInput = page.getByLabel('Search library');
    await expect(searchInput).toBeFocused();
  });

  test('shows no results message for invalid query', async ({ page }) => {
    const searchInput = page.getByLabel('Search library');
    await searchInput.fill('xyznonexistent123');
    // Wait for debounce
    await page.waitForTimeout(300);
    await expect(page.getByText('No results for "xyznonexistent123"')).toBeVisible({
      timeout: 5000,
    });
    await expect(page.getByText('Try a different search term')).toBeVisible();
  });

  test('clearing search returns to empty state', async ({ page }) => {
    const searchInput = page.getByLabel('Search library');
    await searchInput.fill('test');
    await page.waitForTimeout(300);
    await searchInput.fill('');
    await expect(page.getByText('Search your library')).toBeVisible();
  });

  test('search icon is visible', async ({ page }) => {
    // The search icon should be present
    const searchContainer = page.locator('.relative');
    await expect(searchContainer).toBeVisible();
  });
});

test.describe('Search Responsive', () => {
  test('search page works on mobile', async ({ page }) => {
    await page.setViewportSize({ width: 375, height: 667 });
    await page.goto('/search');
    const searchInput = page.getByLabel('Search library');
    await expect(searchInput).toBeVisible();
    await searchInput.fill('test');
    await expect(searchInput).toHaveValue('test');
  });

  test('search page works on desktop', async ({ page }) => {
    await page.setViewportSize({ width: 1920, height: 1080 });
    await page.goto('/search');
    const searchInput = page.getByLabel('Search library');
    await expect(searchInput).toBeVisible();
  });
});
