import {
  VIEWPORT_LIST,
  appConsoleErrors,
  expect,
  expectNoAppConsoleErrors,
  expectNoBlockedRequests,
  test,
} from './fixtures/test';

/**
 * Screens a signed-out visitor can actually reach, at both target viewports.
 *
 * The shim runs *unauthenticated* here (no seeded secure storage) — which is
 * exactly what a first launch looks like: `auth.init()` finds no credentials,
 * the layout gate keeps `/` and `/login` public and bounces everything else.
 */
test.use({ tauriMock: { authenticated: false } });

for (const [viewportName, size] of VIEWPORT_LIST) {
  test.describe(`${viewportName} ${size.width}x${size.height}`, () => {
    test('landing page renders the signed-out hero and CTA', async ({
      page,
      captureScreenshot,
      consoleErrors,
      blockedRequests,
    }) => {
      await page.setViewportSize(size);
      await page.goto('/');

      await expect(page).toHaveURL(/\/$/);
      await expect(page.getByRole('heading', { level: 1, name: /Your library/ })).toBeVisible();
      const cta = page.getByRole('link', { name: 'Connect your server' }).first();
      await expect(cta).toBeVisible();

      await captureScreenshot('landing', viewportName);
      expectNoAppConsoleErrors(consoleErrors);
      expectNoBlockedRequests(blockedRequests);
    });

    test('landing renders every narrative section (ticket 43)', async ({ page, consoleErrors }) => {
      await page.setViewportSize(size);
      await page.goto('/');

      // §12 order: hero → ritual → promises → surfaces → trust → connection → CTA.
      for (const name of [
        /Three beats, every time you sit down/,
        /A client that behaves like it owns the library/,
        /Six surfaces\. Nothing hidden/,
        /Nothing leaves this machine/,
        /Three steps, then it stays out of the way/,
        /Open your own library/,
      ]) {
        await expect(page.getByRole('heading', { name })).toBeVisible();
      }

      expectNoAppConsoleErrors(consoleErrors);
    });

    test('landing CTA leads to the login form', async ({ page, consoleErrors }) => {
      await page.setViewportSize(size);
      await page.goto('/');

      await page.getByRole('link', { name: 'Connect your server' }).first().click();
      await expect(page).toHaveURL(/\/login/);
      await expect(page.getByRole('heading', { name: 'Resonance' })).toBeVisible();

      expectNoAppConsoleErrors(consoleErrors);
    });

    test('login page renders every field and the primary action', async ({
      page,
      captureScreenshot,
      consoleErrors,
      blockedRequests,
    }) => {
      await page.setViewportSize(size);
      await page.goto('/login');

      await expect(page.getByRole('heading', { name: 'Resonance' })).toBeVisible();
      await expect(page.getByText('Connect to your Navidrome server')).toBeVisible();
      await expect(page.getByLabel('Server URL')).toBeVisible();
      await expect(page.getByLabel('Username')).toBeVisible();
      await expect(page.getByLabel('Password')).toBeVisible();
      await expect(page.getByRole('button', { name: 'Connect' })).toBeVisible();

      await captureScreenshot('login', viewportName);
      expectNoAppConsoleErrors(consoleErrors);
      expectNoBlockedRequests(blockedRequests);
    });

    test('protected routes bounce signed-out visitors to /login', async ({
      page,
      consoleErrors,
    }) => {
      await page.setViewportSize(size);

      for (const path of [
        '/search',
        '/settings',
        '/downloads',
        '/playlists',
        '/genres',
        '/folders',
      ]) {
        await page.goto(path);
        await expect(page).toHaveURL(/\/login/);
      }

      expectNoAppConsoleErrors(consoleErrors);
    });
  });
}

/**
 * The 404 surface needs an authenticated session: the layout gate redirects
 * *any* non-public URL — including unknown ones — to /login before the error
 * boundary can render, so a signed-out visitor never sees "Something went
 * wrong" at all. (That ordering is the app's own contract; this test pins it.)
 */
test.describe('error surface (authenticated)', () => {
  test.use({ tauriMock: { authenticated: true } });

  for (const [viewportName, size] of VIEWPORT_LIST) {
    test(`${viewportName}: unknown route renders the error boundary`, async ({
      page,
      captureScreenshot,
      consoleErrors,
    }) => {
      await page.setViewportSize(size);
      await page.goto('/nonexistent-page-12345');

      await expect(page.getByRole('heading', { name: 'Something went wrong' })).toBeVisible();
      await expect(page).toHaveURL(/nonexistent-page-12345/);

      await captureScreenshot('error-404', viewportName);

      // Navigating to a URL that does not exist *should* log the dev server's
      // 404 response and SvelteKit's own "Not found" message — that is the app
      // reporting the error this test asked for. Everything else stays fatal.
      const EXPECTED_404_NOISE = [
        /Failed to load resource: the server responded with a status of 404/,
        /SvelteKitError: Not found/,
      ];
      const unexpected = appConsoleErrors(consoleErrors).filter(
        (text) => !EXPECTED_404_NOISE.some((pattern) => pattern.test(text)),
      );
      expect(unexpected, 'console errors beyond the expected 404 logging').toEqual([]);
    });
  }
});
