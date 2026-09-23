import { test, expect } from '@playwright/test';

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
    await expect(page.getByText('Beta')).toBeVisible();
  });

  test('shows validation error when submitting empty form', async ({ page }) => {
    await page.getByRole('button', { name: 'Connect' }).click();
    await expect(page.getByText('Please fill in all fields.')).toBeVisible();
  });

  test('shows validation error for invalid URL', async ({ page }) => {
    await page.getByLabel('Server URL').fill('not-a-url');
    await page.getByLabel('Username').fill('user');
    await page.getByLabel('Password').fill('pass');
    await page.getByRole('button', { name: 'Connect' }).click();
    await expect(page.getByText('Invalid URL format')).toBeVisible();
  });

  test('shows validation error for URL without protocol', async ({ page }) => {
    await page.getByLabel('Server URL').fill('music.example.com');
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
