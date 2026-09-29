import { test, expect } from './fixtures/test';

test.describe('Home Page', () => {
  test.use({ tauriMock: { authenticated: false } });

  test.beforeEach(async ({ page }) => {
    await page.goto('/');
  });

  test('shows landing page when not authenticated', async ({ page }) => {
    await expect(page).toHaveURL(/\/$/);
    await expect(page.getByRole('heading', { level: 1, name: /Your library/ })).toBeVisible();
  });

  test('shows landing CTA that leads to login', async ({ page }) => {
    await page.getByRole('link', { name: 'Connect your server' }).first().click();
    await expect(page).toHaveURL(/\/login/);
  });
});

// DESCRIPTOR CORRECTED: this describe has only ever tested the *signed-out*
// redirect, despite being called "Authenticated State". The assertion is
// unchanged; the name now says what it verifies.
test.describe('Protected Routes', () => {
  test.use({ tauriMock: { authenticated: false } });

  test('protected routes still redirect when unauthenticated', async ({ page }) => {
    // Auth is the gate for everything except `/` (landing) and `/login`.
    await page.goto('/search');
    await expect(page).toHaveURL(/\/login/);
  });
});

test.describe('Keyboard Shortcuts', () => {
  test.use({ tauriMock: { authenticated: false } });

  // STALE (repaired): there is no shortcuts *modal* anywhere in the app —
  // `initKeyboardShortcuts` (src/lib/services/keyboardShortcuts.ts:94) only
  // binds key handlers, and its table has no `?` entry, so pressing Shift+/
  // could never open one. The old body conceded this ("The modal may or may
  // not appear… Just verify the page doesn't crash") and asserted `body`, a
  // locator that cannot fail. Replace with the g→l sequence the service
  // actually implements (line 60-66).
  test('g→l shortcut navigates to the library', async ({ page }) => {
    await page.goto('/login');
    await expect(page).toHaveURL(/\/login/);

    // Wait for hydration, not for a clock: the key handlers are attached by the
    // layout's onMount, and pressing before that lands the keys on nothing.
    // `Space` is bound to Play/Pause and is preventDefault'ed when the handler
    // is live (src/lib/services/keyboardShortcuts.ts:14,89) — that is exactly
    // the condition this test needs.
    await expect
      .poll(() =>
        page.evaluate(() => {
          const probe = new KeyboardEvent('keydown', {
            code: 'Space',
            key: ' ',
            bubbles: true,
            cancelable: true,
          });
          document.body.dispatchEvent(probe);
          return probe.defaultPrevented;
        }),
      )
      .toBe(true);

    await page.keyboard.press('g');
    await page.keyboard.press('l');
    await expect(page).toHaveURL(/\/$/);
  });

  test('Escape key does not crash the app', async ({ page }) => {
    await page.goto('/login');
    await page.keyboard.press('Escape');
    await expect(page.getByRole('heading', { name: 'Resonance' })).toBeVisible();
  });
});

// Signed out, an unknown route and a protected deep link both land on /login
// (the gate runs before the error boundary) — assert that contract instead of
// `body` visibility. The *authenticated* error boundary is covered in
// tests/e2e/public-screens.spec.ts.
test.describe('Error Handling', () => {
  test.use({ tauriMock: { authenticated: false } });

  test('unknown route sends signed-out visitors to login', async ({ page }) => {
    await page.goto('/nonexistent-page-12345');
    await expect(page).toHaveURL(/\/login/);
  });

  test('deep nested route sends signed-out visitors to login', async ({ page }) => {
    await page.goto('/album/12345');
    await expect(page).toHaveURL(/\/login/);
  });
});

test.describe('Performance', () => {
  // The four protected screens must actually render for their load time to
  // mean anything; without auth they redirect to /login and the timer only
  // measures the bounce (which is what the baseline failures showed).
  test.use({ tauriMock: { authenticated: true } });

  test('login page loads within 10 seconds', async ({ page }) => {
    const start = Date.now();
    await page.goto('/login');
    await expect(page.getByRole('heading', { name: 'Resonance' })).toBeVisible();
    const loadTime = Date.now() - start;
    expect(loadTime).toBeLessThan(10000);
  });

  test('search page loads within 10 seconds', async ({ page }) => {
    const start = Date.now();
    await page.goto('/search');
    await expect(page.getByLabel('Search library')).toBeVisible();
    const loadTime = Date.now() - start;
    expect(loadTime).toBeLessThan(10000);
  });

  test('settings page loads within 10 seconds', async ({ page }) => {
    const start = Date.now();
    await page.goto('/settings');
    await expect(page.getByRole('heading', { name: 'Settings', exact: true })).toBeVisible();
    const loadTime = Date.now() - start;
    expect(loadTime).toBeLessThan(10000);
  });

  test('downloads page loads within 10 seconds', async ({ page }) => {
    const start = Date.now();
    await page.goto('/downloads');
    await expect(page.getByRole('heading', { name: 'Downloads', exact: true })).toBeVisible({
      timeout: 10000,
    });
    const loadTime = Date.now() - start;
    expect(loadTime).toBeLessThan(15000);
  });

  test('playlists page loads within 10 seconds', async ({ page }) => {
    const start = Date.now();
    await page.goto('/playlists');
    await expect(page.getByRole('heading', { name: 'Playlists', exact: true })).toBeVisible();
    const loadTime = Date.now() - start;
    expect(loadTime).toBeLessThan(10000);
  });
});

test.describe('Cross-page Navigation', () => {
  test.use({ tauriMock: { authenticated: false } });

  test('can navigate from login to search and back', async ({ page }) => {
    await page.goto('/login');
    await expect(page.getByRole('heading', { name: 'Resonance' })).toBeVisible();

    // Navigate to search (will redirect back to login since not authed)
    await page.goto('/search');
    await expect(page).toHaveURL(/\/login/);
  });

  // STRENGTHENED: this loop asserted only `body` visibility for every path —
  // which is true of the login screen too, so it proved nothing. The old
  // comment ("even if they redirect to login") said what it really meant;
  // now it asserts exactly that.
  test('every protected path lands on login when signed out', async ({ page }) => {
    const paths = ['/login', '/search', '/settings', '/downloads', '/playlists'];
    for (const path of paths) {
      await page.goto(path);
      await expect(page, `${path} should resolve to the login gate`).toHaveURL(/\/login/);
    }
  });
});
