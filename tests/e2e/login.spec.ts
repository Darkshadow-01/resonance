import { test, expect } from './fixtures/test';

// The login screen is only reachable signed out (the layout gate bounces
// authenticated visitors elsewhere), and this spec is entirely about the
// pre-auth form, so seed no credentials at all.
test.use({ tauriMock: { authenticated: false } });

test.describe('Login Page', () => {
  test.beforeEach(async ({ page }) => {
    await page.goto('/login');
  });

  test('renders login form with all fields', async ({ page }) => {
    await expect(page.getByRole('heading', { name: 'Resonance' })).toBeVisible();
    await expect(page.getByText('Connect to your Navidrome server')).toBeVisible();

    await expect(page.getByLabel('Server URL')).toBeVisible();
    await expect(page.getByLabel('Username')).toBeVisible();
    await expect(page.getByLabel('Password')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Connect' })).toBeVisible();
  });

  test('shows Beta badge', async ({ page }) => {
    // Exact: the pre-alpha honesty line below the header also contains "beta"
    // ("Pre-1.0 beta · unsigned builds · …"), so a substring match is two
    // elements and strict mode fails.
    await expect(page.getByText('Beta', { exact: true })).toBeVisible();
    // The honesty line lives inside a collapsed <details>; open it like a user.
    await page.getByText('Verify build integrity').click();
    await expect(page.getByText(/unsigned builds/)).toBeVisible();
  });

  // STALE (repaired): the old expectation asserted the app's own banner
  // "Please fill in all fields." (src/routes/login/+page.svelte:133). All three
  // inputs carry `required`, so the browser's native constraint validation
  // blocks the submit event before the form handler ever runs — the banner is
  // unreachable through the UI. (The app string is only exercised by
  // src/routes/login/__tests__/page.test.ts:113, whose comment says
  // "fireEvent.submit bypasses native required attribute constraint validation".)
  // The repair keeps the test's intent — "an empty submit is rejected and the
  // user is told what's missing" — but asserts what a user actually sees.
  test('shows validation error when submitting empty form', async ({ page }) => {
    await page.getByRole('button', { name: 'Connect' }).click();

    const messages = await page
      .locator('input')
      .evaluateAll((elements) =>
        elements.map((element) => (element as HTMLInputElement).validationMessage),
      );
    expect(messages, 'native constraint messages on serverUrl/username/password').toEqual([
      'Please fill out this field.',
      'Please fill out this field.',
      'Please fill out this field.',
    ]);
    // Nothing was submitted: still on the login screen.
    await expect(page).toHaveURL(/\/login/);
  });

  // STALE (repaired): same cause — `type="url"` makes the browser reject
  // "not-a-url" natively ("Please enter a URL.") before `validateUrl()` runs,
  // so the app's "Invalid URL format. Example: …" banner never appears. The
  // app-level message was unreachable with every candidate tried (`http://`,
  // `:99999`, `foo://bar`, a host containing a space, bare `https://`).
  test('shows validation error for invalid URL', async ({ page }) => {
    await page.getByLabel('Server URL').fill('not-a-url');
    await page.getByLabel('Username').fill('user');
    await page.getByLabel('Password').fill('pass');
    await page.getByRole('button', { name: 'Connect' }).click();

    const message = await page
      .getByLabel('Server URL')
      .evaluate((element) => (element as HTMLInputElement).validationMessage);
    expect(message, 'native URL validation message').toBe('Please enter a URL.');
    await expect(page).toHaveURL(/\/login/);
  });

  // STALE (repaired, original assertion preserved): "music.example.com" is
  // caught natively (no scheme → "Please enter a URL."), so the app's protocol
  // check never saw it. `ftp://…` passes native validation and lands in
  // `validateUrl()` (src/routes/login/+page.svelte:25), which is the code path
  // this test was written for — the asserted string is unchanged.
  test('shows validation error for URL with unsupported protocol', async ({ page }) => {
    await page.getByLabel('Server URL').fill('ftp://music.example.com');
    await page.getByLabel('Username').fill('user');
    await page.getByLabel('Password').fill('pass');
    await page.getByRole('button', { name: 'Connect' }).click();
    await expect(page.getByText('must start with https:// or http://')).toBeVisible();
  });

  test('shows HTTP warning for insecure URL', async ({ page }) => {
    await page.getByLabel('Server URL').fill('http://localhost:4533');
    await page.getByLabel('Username').fill('user');
    await page.getByLabel('Password').fill('pass');
    await page.getByRole('button', { name: 'Connect' }).click();
    await expect(page.getByText('Insecure Connection Warning')).toBeVisible();
    await expect(page.getByText('Connect Anyway')).toBeVisible();
    await expect(page.getByText('Go Back')).toBeVisible();
  });

  test('HTTP warning can be dismissed', async ({ page }) => {
    await page.getByLabel('Server URL').fill('http://localhost:4533');
    await page.getByLabel('Username').fill('user');
    await page.getByLabel('Password').fill('pass');
    await page.getByRole('button', { name: 'Connect' }).click();
    await expect(page.getByText('Insecure Connection Warning')).toBeVisible();

    await page.getByText('Go Back').click();
    await expect(page.getByText('Insecure Connection Warning')).not.toBeVisible();
    await expect(page.getByLabel('Server URL')).toBeVisible();
  });

  test('accepts valid HTTPS URL without warning', async ({ page }) => {
    await page.getByLabel('Server URL').fill('https://music.example.com');
    await page.getByLabel('Username').fill('user');
    await page.getByLabel('Password').fill('pass');
    // Should not show HTTP warning
    await expect(page.getByText('Insecure Connection Warning')).not.toBeVisible();
  });

  test('password field is masked', async ({ page }) => {
    const passwordField = page.getByLabel('Password');
    await expect(passwordField).toHaveAttribute('type', 'password');
  });

  test('form inputs have correct placeholders', async ({ page }) => {
    await expect(page.getByLabel('Server URL')).toHaveAttribute(
      'placeholder',
      'https://music.yourdomain.com',
    );
  });

  test('server URL input accepts various valid formats', async ({ page }) => {
    const urlInput = page.getByLabel('Server URL');

    await urlInput.fill('https://navidrome.example.com');
    await expect(urlInput).toHaveValue('https://navidrome.example.com');

    await urlInput.fill('http://192.168.1.100:4533');
    await expect(urlInput).toHaveValue('http://192.168.1.100:4533');

    await urlInput.fill('https://music.example.com:8443/subsonic');
    await expect(urlInput).toHaveValue('https://music.example.com:8443/subsonic');
  });
});
