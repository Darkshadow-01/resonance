import { test, expect, type Page } from '@playwright/test';

const GB = 1024 * 1024 * 1024;

async function signInDemo(page: Page): Promise<void> {
  await page.goto('/login');
  await page.getByRole('button', { name: 'Open demo library' }).click();
  await expect(page).toHaveURL('/');
}

async function openSettings(page: Page): Promise<void> {
  await page.goto('/settings');
  await expect(page.getByRole('heading', { name: 'Settings' })).toBeVisible();
}

test('fresh desktop preferences match the spec defaults', async ({ page }) => {
  await signInDemo(page);
  await openSettings(page);

  await expect(page.getByRole('checkbox', { name: /Wi-Fi-only downloads/i })).toBeChecked();
  await expect(page.getByRole('checkbox', { name: /Scrobble plays/i })).not.toBeChecked();
  await expect(page.getByLabel('Max bitrate', { exact: true })).toHaveValue('0');
  await expect(page.getByRole('checkbox', { name: /Require HTTPS/i })).toBeChecked();
  await expect(page.getByLabel('Cache cap (GB)')).toHaveValue('10');
});

test('settings edits persist across reload with mocked backend IPC', async ({ page }) => {
  await page.addInitScript((defaultCapBytes) => {
    const STORAGE_KEY = '__resonance_e2e_cache_cap__';
    const win = window as unknown as {
      __E2E_IPC_CALLS__: unknown[];
      __RESONANCE_TEST_HANDLERS__: Record<string, (args?: Record<string, unknown>) => unknown>;
    };
    win.__E2E_IPC_CALLS__ = [];
    win.__RESONANCE_TEST_HANDLERS__ = {
      get_max_cache_size: () => {
        const stored = localStorage.getItem(STORAGE_KEY);
        return stored === null ? defaultCapBytes : Number(stored);
      },
      set_max_cache_size: (args) => {
        const maxSizeBytes = Number(args?.maxSizeBytes);
        win.__E2E_IPC_CALLS__.push({ cmd: 'set_max_cache_size', maxSizeBytes });
        localStorage.setItem(STORAGE_KEY, String(maxSizeBytes));
        return null;
      },
    };
  }, 10 * GB);

  await signInDemo(page);
  await openSettings(page);

  const wifiOnly = page.getByRole('checkbox', { name: /Wi-Fi-only downloads/i });
  const scrobble = page.getByRole('checkbox', { name: /Scrobble plays/i });
  const requireHttps = page.getByRole('checkbox', { name: /Require HTTPS/i });
  const maxBitrate = page.getByLabel('Max bitrate', { exact: true });
  const cacheCap = page.getByLabel('Cache cap (GB)');

  await wifiOnly.uncheck();
  await scrobble.check();
  await requireHttps.uncheck();
  await maxBitrate.selectOption('192');
  await cacheCap.fill('12');
  await page.getByRole('button', { name: 'Save cap' }).click();
  await expect(page.getByText('Cache cap set to 12 GB.')).toBeVisible();

  await expect
    .poll(() => page.evaluate(() => (window as unknown as { __E2E_IPC_CALLS__: unknown[] }).__E2E_IPC_CALLS__))
    .toContainEqual({ cmd: 'set_max_cache_size', maxSizeBytes: 12 * GB });

  await page.reload();
  await expect(page.getByRole('heading', { name: 'Settings' })).toBeVisible();
  await expect(page.getByRole('checkbox', { name: /Wi-Fi-only downloads/i })).not.toBeChecked();
  await expect(page.getByRole('checkbox', { name: /Scrobble plays/i })).toBeChecked();
  await expect(page.getByRole('checkbox', { name: /Require HTTPS/i })).not.toBeChecked();
  await expect(page.getByLabel('Max bitrate', { exact: true })).toHaveValue('192');
  await expect(page.getByLabel('Cache cap (GB)')).toHaveValue('12');
});

test('test-controlled IPC handler feeds Settings state', async ({ page }) => {
  await page.addInitScript(() => {
    (window as unknown as Record<string, unknown>).__RESONANCE_TEST_HANDLERS__ = {
      get_max_cache_size: () => 7 * 1024 * 1024 * 1024,
    };
  });

  await signInDemo(page);
  await openSettings(page);

  await expect(page.getByLabel('Cache cap (GB)')).toHaveValue('7');
});
