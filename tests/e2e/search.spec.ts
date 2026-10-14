import { test, expect } from './fixtures/test';

// /search is behind the auth gate: seed the demo server through the shim so
// the screen under test actually renders (otherwise the layout redirects to
// /login and every assertion here measures the wrong page).
test.use({ tauriMock: { authenticated: true } });

test.describe('Search Page', () => {
  test.beforeEach(async ({ page }) => {
    await page.goto('/search');
  });

  // STALE (repaired): the placeholder is three ASCII dots
  // (src/routes/search/+page.svelte:127), not the "…" ellipsis the old spec
  // asked for — the assertion could never match.
  test('renders search input with placeholder', async ({ page }) => {
    const searchInput = page.getByPlaceholder('Artists, albums, tracks...');
    await expect(searchInput).toBeVisible();
  });

  test('search input has correct aria-label', async ({ page }) => {
    const searchInput = page.getByLabel('Search library');
    await expect(searchInput).toBeVisible();
  });

  // STALE (repaired): the empty-state description was reworded to
  // "Find artists, albums, and tracks — results appear instantly."
  // (src/routes/search/+page.svelte:190); the old spec expected
  // "Artists, albums, tracks, genres", which no longer exists anywhere.
  test('shows empty state when no query', async ({ page }) => {
    await expect(page.getByText('Search your library')).toBeVisible();
    await expect(
      page.getByText('Find artists, albums, and tracks — results appear instantly.'),
    ).toBeVisible();
  });

  // Was `test.fail` while the defect existed: commit e570eb5 (a formatting-only
  // Prettier pass) stripped the `autofocus` attribute this assertion was
  // written against. Repaired by focusing the field from an effect in
  // src/routes/search/+page.svelte — code, so no formatter can drop it again.
  test('search input is focused on page load', async ({ page }) => {
    const searchInput = page.getByLabel('Search library');
    await expect(searchInput).toBeFocused();
  });

  // STALE (repaired): copy changed AND the hard sleep is gone. The debounce is
  // handled by the assertion's own retry — we wait on the *condition*.
  // `&ldquo;`/`&rdquo;` are curly quotes (src/routes/search/+page.svelte:221),
  // and the helper line is now "Try checking spelling or syncing your library."
  // (line 222).
  test('shows no results message for invalid query', async ({ page }) => {
    const searchInput = page.getByLabel('Search library');
    await searchInput.fill('xyznonexistent123');
    await expect(page.getByText('No results for “xyznonexistent123”')).toBeVisible();
    await expect(page.getByText('Try checking spelling or syncing your library.')).toBeVisible();
  });

  // Sleep removed: the empty-state assertion retries until the debounced
  // re-query lands, instead of guessing 300ms.
  test('clearing search returns to empty state', async ({ page }) => {
    const searchInput = page.getByLabel('Search library');
    await searchInput.fill('test');
    await searchInput.fill('');
    await expect(page.getByText('Search your library')).toBeVisible();
  });

  // STALE (repaired): `page.locator('.relative')` matches the field wrapper
  // *and* every recent-search chip wrapper (src/routes/search/+page.svelte:165),
  // so the assertion was either ambiguous or measuring an unrelated node. Scope
  // through the field the icon decorates and assert the icon itself renders.
  test('search icon is visible', async ({ page }) => {
    const searchFieldWrapper = page.getByLabel('Search library').locator('xpath=..');
    await expect(searchFieldWrapper).toBeVisible();
    await expect(searchFieldWrapper.locator('svg').first()).toBeVisible();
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
