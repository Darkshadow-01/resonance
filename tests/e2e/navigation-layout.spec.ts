import { test, expect } from './fixtures/test';

// Everything in this file is about the signed-out chrome (landing/login,
// responsive form, a11y, keyboard) except the two tests that opt into the
// shim explicitly.
test.use({ tauriMock: { authenticated: false } });

test.describe('Navigation & Layout', () => {
  test('serves the landing page to unauthenticated visitors', async ({ page }) => {
    await page.goto('/');
    await expect(page).toHaveURL(/\/$/);
    await expect(page.getByRole('link', { name: 'Connect server' })).toBeVisible();
  });

  test('redirects unauthenticated user away from protected routes', async ({ page }) => {
    await page.goto('/playlists');
    await expect(page).toHaveURL(/\/login/);
  });

  test('login page has correct page title structure', async ({ page }) => {
    await page.goto('/login');
    const heading = page.getByRole('heading', { name: 'Resonance' });
    await expect(heading).toBeVisible();
    await expect(heading).toHaveCSS('font-family', /Instrument Serif/);
  });

  test('login form is centered on page', async ({ page }) => {
    await page.goto('/login');
    const form = page.locator('.max-w-md');
    await expect(form).toBeVisible();
  });
});

// STALE (repaired): the old test navigated to /login *signed out* and
// asserted the login heading — it could not see a sidebar, because the nav is
// rendered only for authenticated, non-login, non-mobile layouts
// (src/routes/+layout.svelte:148). The title promised sidebar links the body
// never checked; now it does, with the shim seeding a session.
test.describe('Sidebar', () => {
  test.use({ tauriMock: { authenticated: true } });

  test('sidebar shows all navigation links', async ({ page }) => {
    await page.goto('/');
    const aside = page.locator('aside');
    const mainNav = aside.getByRole('navigation', { name: 'Main navigation' });
    for (const label of ['Home', 'Library', 'Albums', 'Artists', 'Browse']) {
      await expect(mainNav.getByRole('link', { name: label, exact: true })).toBeVisible();
    }
    const libraryNav = aside.getByRole('navigation', { name: 'Your library' });
    for (const label of ['Favorites', 'Playlists', 'Folders', 'Downloads', 'Queue']) {
      await expect(libraryNav.getByRole('link', { name: label, exact: true })).toBeVisible();
    }
    await expect(aside.getByRole('link', { name: 'Search', exact: true })).toBeVisible();
    await expect(aside.getByRole('link', { name: 'Settings', exact: true })).toBeVisible();
    await expect(aside.getByRole('link', { name: 'Resonance', exact: true })).toBeVisible();
  });
});

// The error boundary itself is only reachable signed in (the gate rewrites
// unknown routes to /login otherwise), so this one test opts into the shim —
// that is what makes "renders correctly" testable at all.
test.describe('Error page', () => {
  test.use({ tauriMock: { authenticated: true } });

  // STRENGTHENED: was `expect(page.locator('body')).toBeVisible()` after a
  // signed-out visit that never reaches the error page.
  test('error page renders correctly', async ({ page }) => {
    await page.goto('/nonexistent-route');
    await expect(page).toHaveURL(/nonexistent-route/);
    await expect(page.getByRole('heading', { name: 'Something went wrong' })).toBeVisible();
  });
});

test.describe('Responsive Layout', () => {
  test('login form adapts to mobile viewport', async ({ page }) => {
    await page.setViewportSize({ width: 375, height: 667 });
    await page.goto('/login');
    await expect(page.getByRole('heading', { name: 'Resonance' })).toBeVisible();
    await expect(page.getByLabel('Server URL')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Connect' })).toBeVisible();
  });

  test('login form adapts to tablet viewport', async ({ page }) => {
    await page.setViewportSize({ width: 768, height: 1024 });
    await page.goto('/login');
    await expect(page.getByRole('heading', { name: 'Resonance' })).toBeVisible();
    await expect(page.getByLabel('Server URL')).toBeVisible();
  });

  test('login form adapts to desktop viewport', async ({ page }) => {
    await page.setViewportSize({ width: 1920, height: 1080 });
    await page.goto('/login');
    await expect(page.getByRole('heading', { name: 'Resonance' })).toBeVisible();
    await expect(page.getByLabel('Server URL')).toBeVisible();
  });

  test('login form is usable on narrow screens', async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 568 });
    await page.goto('/login');
    await page.getByLabel('Server URL').fill('https://music.example.com');
    await page.getByLabel('Username').fill('user');
    await page.getByLabel('Password').fill('pass');
    await expect(page.getByRole('button', { name: 'Connect' })).toBeVisible();
  });
});

test.describe('Visual Design', () => {
  test('login page has dark background', async ({ page }) => {
    await page.goto('/login');
    const bg = page.locator('.min-h-screen');
    await expect(bg).toHaveCSS('background-color', /rgb/);
  });

  test('login card has surface background', async ({ page }) => {
    await page.goto('/login');
    const card = page.locator('.max-w-md');
    await expect(card).toBeVisible();
  });

  test('form inputs have consistent styling', async ({ page }) => {
    await page.goto('/login');
    const inputs = page.locator('input');
    await expect(inputs).toHaveCount(3); // serverUrl, username, password

    for (let i = 0; i < 3; i++) {
      const input = inputs.nth(i);
      await expect(input).toHaveCSS('border-radius', /8px|0.5rem/);
    }
  });

  test('Connect button has accent color', async ({ page }) => {
    await page.goto('/login');
    const button = page.getByRole('button', { name: 'Connect' });
    await expect(button).toHaveCSS('background-color', /rgb/);
  });
});

test.describe('Accessibility', () => {
  test('all form fields have labels', async ({ page }) => {
    await page.goto('/login');
    await expect(page.getByLabel('Server URL')).toBeVisible();
    await expect(page.getByLabel('Username')).toBeVisible();
    await expect(page.getByLabel('Password')).toBeVisible();
  });

  test('form fields have required attribute', async ({ page }) => {
    await page.goto('/login');
    await expect(page.getByLabel('Server URL')).toHaveAttribute('required');
    await expect(page.getByLabel('Username')).toHaveAttribute('required');
    await expect(page.getByLabel('Password')).toHaveAttribute('required');
  });

  test('submit button has correct type', async ({ page }) => {
    await page.goto('/login');
    const button = page.getByRole('button', { name: 'Connect' });
    await expect(button).toHaveAttribute('type', 'submit');
  });

  // STALE (repaired): same root cause as tests/e2e/login.spec.ts — the inputs
  // are `required`, so the browser stops the submit before the app's banner
  // ("Please fill in all fields.") can render. What a user actually gets is
  // the native constraint message; that is what is asserted now, plus proof
  // the form did not go anywhere.
  test('error messages are visible when present', async ({ page }) => {
    await page.goto('/login');
    await page.getByRole('button', { name: 'Connect' }).click();
    const message = await page
      .getByLabel('Server URL')
      .evaluate((element) => (element as HTMLInputElement).validationMessage);
    expect(message, 'native constraint message').toBe('Please fill out this field.');
    await expect(page).toHaveURL(/\/login/);
  });
});

test.describe('Keyboard Navigation', () => {
  test('can tab through form fields', async ({ page }) => {
    await page.goto('/login');
    await page.getByLabel('Server URL').click();
    await page.keyboard.press('Tab');
    await expect(page.getByLabel('Username')).toBeFocused();
    await page.keyboard.press('Tab');
    await expect(page.getByLabel('Password')).toBeFocused();
    await page.keyboard.press('Tab');
    await expect(page.getByRole('button', { name: 'Connect' })).toBeFocused();
  });

  // The assertion is unchanged; it now has something to observe. Outside the
  // Tauri IPC layer this submit used to die inside `pingServer`
  // (src/lib/services/subsonic.ts:43 always invokes `ping_server`) and leak
  // "Cannot read properties of undefined (reading 'invoke')" into the page —
  // the shim answers `ping_server` with a connection error for unreachable
  // hosts, which is the same failure the real backend produces for
  // invalid.example.com.
  test('can submit form with Enter key', async ({ page }) => {
    await page.goto('/login');
    await page.getByLabel('Server URL').fill('https://invalid.example.com');
    await page.getByLabel('Username').fill('user');
    await page.getByLabel('Password').fill('pass');
    await page.getByLabel('Password').press('Enter');
    // Should attempt to connect (will fail but form should submit). The app
    // reports it twice — an inline alert in the form and a toast — so scope to
    // the form's own alert inside <main>; the toast lives outside it.
    await expect(
      page
        .getByRole('main')
        .getByRole('alert')
        .filter({ hasText: /Failed to connect|Invalid|error/i }),
    ).toBeVisible({ timeout: 10000 });
  });
});
