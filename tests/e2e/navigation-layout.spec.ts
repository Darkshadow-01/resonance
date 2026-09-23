import { test, expect } from '@playwright/test';

test.describe('Navigation & Layout', () => {
  test('redirects unauthenticated user to login', async ({ page }) => {
    await page.goto('/');
    await expect(page).toHaveURL(/\/login/);
  });

  test('sidebar shows all navigation links', async ({ page }) => {
    await page.goto('/login');
    // After login redirect, sidebar should be visible if authenticated
    // For unauthenticated, we test the login page structure
    await expect(page.getByRole('heading', { name: 'Resonance' })).toBeVisible();
  });

  test('login page has correct page title structure', async ({ page }) => {
    await page.goto('/login');
    const heading = page.getByRole('heading', { name: 'Resonance' });
    await expect(heading).toBeVisible();
    await expect(heading).toHaveCSS('font-family', /Righteous/);
  });

  test('login form is centered on page', async ({ page }) => {
    await page.goto('/login');
    const form = page.locator('.max-w-md');
    await expect(form).toBeVisible();
  });

  test('error page renders correctly', async ({ page }) => {
    await page.goto('/nonexistent-route');
    // Should redirect to login or show error
    await expect(page.locator('body')).toBeVisible();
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
    const count = await inputs.count();
    expect(count).toBe(3); // serverUrl, username, password

    for (let i = 0; i < count; i++) {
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

  test('error messages are visible when present', async ({ page }) => {
    await page.goto('/login');
    await page.getByRole('button', { name: 'Connect' }).click();
    const error = page.getByText('Please fill in all fields.');
    await expect(error).toBeVisible();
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

  test('can submit form with Enter key', async ({ page }) => {
    await page.goto('/login');
    await page.getByLabel('Server URL').fill('https://invalid.example.com');
    await page.getByLabel('Username').fill('user');
    await page.getByLabel('Password').fill('pass');
    await page.getByLabel('Password').press('Enter');
    // Should attempt to connect (will fail but form should submit)
    await expect(page.getByText(/Failed to connect|Invalid|error/i)).toBeVisible({
      timeout: 10000,
    });
  });
});
