import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: './tests/e2e',
  globalSetup: './tests/e2e/global-setup.js',
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 2 : 0,
  workers: 1,
  reporter: [['html', { open: 'never' }], ['list']],
  use: {
    baseURL: 'http://localhost:3000',
    trace: 'on-first-retry',
    screenshot: 'only-on-failure',
    video: 'retain-on-failure',
    viewport: { width: 1280, height: 720 },
    actionTimeout: 10000,
    navigationTimeout: 15000,
  },
  // Web-first assertions wait on conditions; the budget is only here so a cold
  // Vite compile (first run after `node_modules` changes) can't time one out.
  // Measured: the very first load of this `ssr = false` app takes ~8s cold
  // uncontended (and >10s under CPU contention — it timed out at 10s once),
  // later loads ~2s. 20s covers the cold path without slowing green runs
  // (assertions resolve as soon as they're true; only failures wait longer).
  expect: {
    timeout: 20000,
  },
  projects: [
    {
      name: 'chromium',
      use: { browserName: 'chromium' },
    },
  ],
  webServer: {
    command: 'npm run dev',
    port: 3000,
    reuseExistingServer: !process.env.CI,
    // Cold `npm run dev` (vite optimize + svelte-kit sync) can exceed 60s.
    timeout: 180000,
  },
  timeout: 30000,
});
