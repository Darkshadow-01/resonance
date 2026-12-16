import { test, expect } from './fixtures/test';

// /downloads is behind the auth gate. The shim seeds two downloaded tracks,
// so every assertion below is about the real offline library — the old spec's
// "or redirects to login" / `if (onDownloads)` branches existed only because
// it ran with no backend at all.
test.use({ tauriMock: { authenticated: true } });

test.describe('Downloads Page', () => {
  test.beforeEach(async ({ page }) => {
    await page.goto('/downloads');
  });

  // STALE (repaired): the old test branched on the URL after a 4s sleep and
  // accepted *either* the downloads screen or the login screen. Auth is now
  // deterministic, so the branch (and its sleep) is gone. `exact` is required:
  // "Downloads" as a substring also matched the <h2>No downloads yet</h2>
  // heading, which is what made the baseline run fail with a strict-mode
  // violation.
  test('renders the Downloads heading', async ({ page }) => {
    await expect(page).toHaveURL(/\/downloads/);
    await expect(page.getByRole('heading', { name: 'Downloads', exact: true })).toBeVisible();
  });

  // The old `if (page.url().includes(…))` guard made this assertion a no-op
  // whenever the guard was false — it could not fail.
  test('shows subtitle when on downloads page', async ({ page }) => {
    await expect(page.getByText('Offline music library')).toBeVisible();
  });

  // STALE (repaired): the premise "no downloads" contradicts the seeded
  // fixture (2 tracks). The old body was also guarded by the same dead `if`,
  // so it passed vacuously. Now: the offline library is listed, and the empty
  // state is proven absent.
  test('shows the seeded offline library instead of the empty state', async ({ page }) => {
    await expect(page.getByRole('heading', { name: 'Downloaded', exact: true })).toBeVisible();
    await expect(page.getByText('2 tracks')).toBeVisible();
    await expect(
      page.getByRole('list', { name: 'Downloaded tracks' }).getByRole('listitem'),
    ).toHaveCount(2);
    await expect(page.getByText('No downloads yet')).toHaveCount(0);
  });

  test('shows Downloaded section header', async ({ page }) => {
    await expect(page.getByRole('heading', { name: 'Downloaded', exact: true })).toBeVisible();
  });
});

test.describe('Downloads Responsive', () => {
  test.use({ tauriMock: { authenticated: true } });

  // Both old assertions were `expect(page.locator('body')).toBeVisible()` after
  // a 4s sleep — a locator that cannot fail. Replace with the screen's own
  // landmark assertion at each size.
  test('downloads page works on mobile', async ({ page }) => {
    await page.setViewportSize({ width: 375, height: 667 });
    await page.goto('/downloads');
    await expect(page.getByRole('heading', { name: 'Downloads', exact: true })).toBeVisible();
    await expect(page.getByText('Offline music library')).toBeVisible();
  });

  test('downloads page works on desktop', async ({ page }) => {
    await page.setViewportSize({ width: 1920, height: 1080 });
    await page.goto('/downloads');
    await expect(page.getByRole('heading', { name: 'Downloads', exact: true })).toBeVisible();
    await expect(page.getByText('Offline music library')).toBeVisible();
  });
});
