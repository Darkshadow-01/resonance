import { test, expect, type Page } from '@playwright/test';

const GB = 1024 * 1024 * 1024;

async function freshLaunch(page: Page): Promise<void> {
  await page.goto('/');
  await expect(page).toHaveURL('/onboarding');
  await expect(
    page.getByRole('heading', { name: /Your music, settled in before the first track/ }),
  ).toBeVisible();
}

async function openConnect(page: Page): Promise<void> {
  await page.getByRole('button', { name: 'Connect server' }).click();
  await expect(page).toHaveURL('/onboarding');
  await expect(
    page.getByRole('heading', { name: 'Where does your music live?' }),
  ).toBeVisible();
}

test('fresh launch opens onboarding, resumes, skips and replays from Settings', async ({ page }) => {
  await freshLaunch(page);

  await expect(page.getByRole('button', { name: 'Open demo library' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Connect server' })).toBeVisible();

  await openConnect(page);
  await page.reload();
  await expect(
    page.getByRole('heading', { name: 'Where does your music live?' }),
  ).toBeVisible();

  await page.getByRole('button', { name: 'Skip for now' }).click();
  await expect(page).toHaveURL('/login');
  await expect(page.getByRole('button', { name: 'Open demo library' })).toBeVisible();

  // Skipping is remembered: a later visit to the landing page stays there.
  await page.goto('/');
  await expect(page).toHaveURL('/');
  await expect(page.getByRole('heading', { level: 1 }).first()).toBeVisible();

  // Sign in normally, then replay onboarding from Settings.
  await page.goto('/login');
  await page.getByRole('button', { name: 'Open demo library' }).click();
  await expect(page).toHaveURL('/');
  await page.goto('/settings');
  await expect(page.getByRole('heading', { name: 'Settings' })).toBeVisible();
  await page.getByRole('button', { name: 'Replay onboarding' }).click();

  await expect(page).toHaveURL('/onboarding');
  await expect(
    page.getByRole('heading', { name: /Your music, settled in before the first track/ }),
  ).toBeVisible();
});

test('demo onboarding sync retries, shows editable defaults and queues the tour hook', async ({
  page,
}) => {
  await page.addInitScript(() => {
    const win = window as unknown as {
      __E2E_CALLS__: Array<{ cmd: string; args?: Record<string, unknown> }>;
      __SYNC_ATTEMPTS__: number;
      __TOUR_EVENTS__: number[];
      __RESONANCE_TEST_WRAPPER__: (
        cmd: string,
        args: Record<string, unknown> | undefined,
        next: () => Promise<unknown>,
      ) => Promise<unknown>;
    };
    win.__E2E_CALLS__ = [];
    win.__SYNC_ATTEMPTS__ = 0;
    win.__TOUR_EVENTS__ = [];
    window.addEventListener('resonance:tour-requested', () => win.__TOUR_EVENTS__.push(Date.now()));
    win.__RESONANCE_TEST_WRAPPER__ = async (cmd, args, next) => {
      win.__E2E_CALLS__.push({ cmd, args });
      if (cmd === 'start_sync') {
        win.__SYNC_ATTEMPTS__ += 1;
        if (win.__SYNC_ATTEMPTS__ === 1) {
          throw new Error(
            'connection dropped https://listener:hunter2@music.example.com/rest/ping?u=listener&t=deadbeef&s=cafebabe',
          );
        }
      }
      return await next();
    };
  });

  await freshLaunch(page);
  await page.getByRole('button', { name: 'Open demo library' }).click();
  await expect(
    page.getByRole('heading', { name: 'Bringing your library in.' }),
  ).toBeVisible();

  // First sync attempt fails; the failure copy is redacted and retry is available.
  const syncAlert = page.getByRole('alert').filter({ hasText: 'Sync failed:' });
  await expect(syncAlert).toBeVisible();
  const alertText = await syncAlert.innerText();
  for (const secret of ['hunter2', 'deadbeef', 'cafebabe']) {
    expect(alertText).not.toContain(secret);
  }
  expect(alertText).toContain('[redacted]');

  await page.getByRole('button', { name: 'Retry sync' }).click();
  await expect(page.getByText('Sync complete — library is ready')).toBeVisible();
  await expect(page.getByTestId('sync-count')).toHaveText(/\d+ \/ \d+/);

  // Defaults match the spec and are editable.
  await expect(page.getByRole('button', { name: 'Original' })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await expect(page.getByRole('checkbox', { name: 'Wi-Fi-only downloads' })).toBeChecked();
  await expect(page.getByRole('checkbox', { name: 'Scrobbling' })).not.toBeChecked();
  await expect(page.getByRole('checkbox', { name: 'Require HTTPS' })).toBeChecked();
  await expect(page.getByLabel('Cache cap (GB)')).toHaveValue('10');

  await page.getByRole('button', { name: '192 kbps' }).click();
  await expect(page.getByRole('button', { name: '192 kbps' })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await page.getByRole('checkbox', { name: 'Wi-Fi-only downloads' }).uncheck();
  await page.getByRole('checkbox', { name: 'Scrobbling' }).check();
  await expect(
    page.getByText(/Opted in — plays will be scrobbled once you finish setup/),
  ).toBeVisible();
  await page.getByLabel('Cache cap (GB)').fill('12');
  await page.getByLabel('Cache cap (GB)').press('Tab');
  await expect(page.getByText('Cache cap set to 12 GB.')).toBeVisible();

  const prefs = await page.evaluate(() => ({
    maxBitrate: localStorage.getItem('resonance.max_bitrate'),
    wifiMaxBitrate: localStorage.getItem('resonance.wifi_max_bitrate'),
    wifiOnly: localStorage.getItem('resonance.wifi_only_downloads'),
    scrobble: localStorage.getItem('resonance.scrobble_enabled'),
  }));
  expect(prefs).toEqual({
    maxBitrate: '192',
    wifiMaxBitrate: '192',
    wifiOnly: 'false',
    scrobble: 'true',
  });

  await expect
    .poll(() =>
      page.evaluate(() => {
        const calls = (
          window as unknown as {
            __E2E_CALLS__: Array<{ cmd: string; args?: Record<string, unknown> }>;
          }
        ).__E2E_CALLS__;
        return calls.some(
          (call) =>
            call.cmd === 'set_max_cache_size' &&
            call.args?.maxSizeBytes === 12 * 1024 * 1024 * 1024,
        );
      }),
    )
    .toBe(true);

  await page.getByRole('button', { name: 'Finish setup' }).click();
  await expect(page).toHaveURL('/');

  const result = await page.evaluate(() => {
    const win = window as unknown as {
      __SYNC_ATTEMPTS__: number;
      __TOUR_EVENTS__: number[];
    };
    return {
      onboarding: JSON.parse(localStorage.getItem('resonance.onboarding') ?? '{}') as {
        status?: string;
        tourPending?: boolean;
      },
      syncAttempts: win.__SYNC_ATTEMPTS__,
      tourEvents: win.__TOUR_EVENTS__.length,
    };
  });
  expect(result.onboarding.status).toBe('completed');
  expect(result.onboarding.tourPending).toBe(false);
  expect(result.syncAttempts).toBe(2);
  expect(result.tourEvents).toBe(1);

  // Completed onboarding does not reopen on the next launch.
  await page.reload();
  await expect(page).toHaveURL('/');
  await expect(page).not.toHaveURL('/onboarding');
});

test('manual HTTPS connect shows loading/success/failure with redaction and saved servers', async ({
  page,
}) => {
  await page.addInitScript(() => {
    const win = window as unknown as {
      __PING__: { mode: 'success' | 'fail'; delay: number; calls: unknown[] };
      __RESONANCE_TEST_HANDLERS__: Record<string, (args?: Record<string, unknown>) => unknown>;
    };
    win.__PING__ = { mode: 'success', delay: 350, calls: [] };
    win.__RESONANCE_TEST_HANDLERS__ = {
      ping_server: async (args) => {
        win.__PING__.calls.push(args);
        const { mode, delay } = win.__PING__;
        if (delay > 0) await new Promise((resolve) => setTimeout(resolve, delay));
        if (mode === 'fail') {
          throw new Error(
            'Connection refused: https://alice:hunter2@music.example.com/rest/ping?u=alice&t=deadbeef&s=cafebabe',
          );
        }
        return null;
      },
    };
  });

  await freshLaunch(page);
  await openConnect(page);

  await page.getByLabel('Server URL').fill('https://music.example.com');
  await page.getByLabel('Username').fill('alice');
  await page.getByLabel('Password').fill('hunter2');
  await page.getByRole('button', { name: 'Test connection' }).click();

  await expect(page.getByRole('button', { name: 'Testing…' })).toBeVisible();
  await expect(page.getByRole('status').filter({ hasText: /Testing connection/ })).toBeVisible();
  await expect(page.getByText('Connected to music.example.com.')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Continue' })).toBeEnabled();

  const pingCall = await page.evaluate(
    () =>
      (
        window as unknown as { __PING__: { calls: Array<Record<string, unknown>> } }
      ).__PING__.calls[0],
  );
  expect(pingCall?.serverUrl).toBe('https://music.example.com');
  expect(pingCall?.username).toBe('alice');
  expect(pingCall).not.toHaveProperty('password');
  expect(String(pingCall?.token)).toMatch(/^[0-9a-f]{32}$/);

  // Reload resumes on Connect with the saved server selectable without re-typing.
  await page.reload();
  await expect(
    page.getByRole('heading', { name: 'Where does your music live?' }),
  ).toBeVisible();
  const savedServer = page.getByRole('button', {
    name: 'Saved server alice at https://music.example.com',
  });
  await expect(savedServer).toBeVisible();
  await page.evaluate(() => {
    (window as unknown as { __PING__: { delay: number } }).__PING__.delay = 0;
  });
  await savedServer.click();
  await expect(page.getByLabel('Server URL')).toHaveValue('https://music.example.com');
  await expect(page.getByLabel('Username')).toHaveValue('alice');
  await expect(page.getByLabel('Password')).toHaveValue('');
  await page.getByRole('button', { name: 'Test connection' }).click();
  await expect(page.getByText('Connected to music.example.com.')).toBeVisible();

  // Failure keeps credentials out of the error message.
  await page.evaluate(() => {
    (window as unknown as { __PING__: { mode: string } }).__PING__.mode = 'fail';
  });
  await page.getByLabel('Server URL').fill('https://bad.example.com');
  await page.getByLabel('Username').fill('alice');
  await page.getByLabel('Password').fill('hunter2');
  await page.getByRole('button', { name: 'Test connection' }).click();
  const failure = page.getByRole('alert').filter({ hasText: 'Connection refused' });
  await expect(failure).toBeVisible();
  const failureText = await failure.innerText();
  for (const secret of ['hunter2', 'deadbeef', 'cafebabe']) {
    expect(failureText).not.toContain(secret);
  }
  expect(failureText).toContain('[redacted]');
});

test('HTTP policy blocks public hosts by default and confirms LAN hosts explicitly', async ({
  page,
}) => {
  await page.addInitScript(() => {
    const win = window as unknown as {
      __PING_CALLS__: unknown[];
      __RESONANCE_TEST_HANDLERS__: Record<string, (args?: Record<string, unknown>) => unknown>;
    };
    win.__PING_CALLS__ = [];
    win.__RESONANCE_TEST_HANDLERS__ = {
      ping_server: (args) => {
        win.__PING_CALLS__.push(args);
        return null;
      },
    };
  });

  await freshLaunch(page);
  await openConnect(page);

  await page.getByLabel('Server URL').fill('http://music.public.example');
  await page.getByLabel('Username').fill('alice');
  await page.getByLabel('Password').fill('hunter2');
  await page.getByRole('button', { name: 'Test connection' }).click();
  await expect(page.getByRole('alert').filter({ hasText: /HTTPS is required/ })).toBeVisible();
  await expect
    .poll(() =>
      page.evaluate(
        () => (window as unknown as { __PING_CALLS__: unknown[] }).__PING_CALLS__.length,
      ),
    )
    .toBe(0);

  await page.getByRole('checkbox', { name: 'Require HTTPS' }).uncheck();
  await page.getByRole('button', { name: 'Test connection' }).click();
  await expect(
    page.getByRole('alertdialog', { name: 'Public HTTP Server' }),
  ).toBeVisible();
  await page.getByLabel('Hostname').fill('wrong.example');
  await page.getByRole('button', { name: 'Connect Over HTTP' }).click();
  await expect(
    page.getByRole('alert').filter({ hasText: /Type “music\.public\.example” exactly/ }),
  ).toBeVisible();
  await page.getByLabel('Hostname').fill('music.public.example');
  await page.getByRole('button', { name: 'Connect Over HTTP' }).click();
  await expect(
    page.getByText('Connected to music.public.example over HTTP (unencrypted).'),
  ).toBeVisible();
  await expect
    .poll(() =>
      page.evaluate(
        () => (window as unknown as { __PING_CALLS__: unknown[] }).__PING_CALLS__.length,
      ),
    )
    .toBe(1);

  // Start fresh for the private LAN host: one explicit warning, then connect.
  await page.evaluate(() => localStorage.clear());
  await page.goto('/');
  await expect(page).toHaveURL('/onboarding');
  await page.getByRole('button', { name: 'Connect server' }).click();
  await page.getByLabel('Server URL').fill('http://192.168.1.20:4533');
  await page.getByLabel('Username').fill('alice');
  await page.getByLabel('Password').fill('hunter2');
  await page.getByRole('button', { name: 'Test connection' }).click();
  await expect(
    page.getByRole('alertdialog', { name: 'Insecure Connection Warning' }),
  ).toBeVisible();
  await page.getByRole('button', { name: 'Connect anyway' }).click();
  await expect(
    page.getByText('Connected to 192.168.1.20 over HTTP (unencrypted).'),
  ).toBeVisible();
  // The reload re-ran the init script, so the fresh document counted only the LAN ping.
  await expect
    .poll(() =>
      page.evaluate(
        () => (window as unknown as { __PING_CALLS__: unknown[] }).__PING_CALLS__.length,
      ),
    )
    .toBe(1);
});


test('demo library works in the shipped Tauri shell path and exits cleanly', async ({ page }) => {
  await page.addInitScript(() => {
    const win = window as unknown as {
      __TAURI_INTERNALS__?: { invoke: (cmd: string, args?: unknown) => Promise<unknown> };
      __TAURI_SHELL_CALLS__?: number;
    };
    win.__TAURI_SHELL_CALLS__ = 0;
    // Mimic the real Tauri shell: invoke exists before the app boots.
    win.__TAURI_INTERNALS__ = {
      invoke: async () => {
        win.__TAURI_SHELL_CALLS__ = (win.__TAURI_SHELL_CALLS__ ?? 0) + 1;
        throw new Error('real Tauri backend should not be used for demo mode');
      },
    };
  });

  await freshLaunch(page);
  const before = await page.evaluate(() => ({
    shim: '__RESONANCE_WEB_SHIM__' in window,
    demoFlag: localStorage.getItem('resonance.demo_mode'),
  }));
  expect(before).toEqual({ shim: false, demoFlag: null });

  await page.getByRole('button', { name: 'Open demo library' }).click();
  await expect(page.getByText('Sync complete — library is ready')).toBeVisible();
  await page.getByRole('button', { name: 'Finish setup' }).click();
  await expect(page).toHaveURL('/');
  await expect(page.locator('main a[href="/album/al-tidal"]').first()).toBeVisible();

  const active = await page.evaluate(() => {
    const storage = { ...localStorage };
    const secureKeys = Object.keys(storage).filter((key) => key.startsWith('resonance_sec_'));
    return {
      shim: '__RESONANCE_WEB_SHIM__' in window,
      demoFlag: storage['resonance.demo_mode'],
      secureKeys,
      serverUrlLeaked: Object.values(storage).some((value) => value.includes('demo.resonance.local')),
    };
  });
  expect(active.shim).toBe(true);
  expect(active.demoFlag).toBe('1');
  expect(active.secureKeys).toEqual([]);
  expect(active.serverUrlLeaked).toBe(false);

  // Reload resumes the demo library through the shim, still virtualizing credentials.
  await page.reload();
  await expect(page).toHaveURL('/');
  await expect(page.locator('main a[href="/album/al-tidal"]').first()).toBeVisible();

  // Signing out clears the demo flag so the real Tauri backend is used again.
  await page.goto('/settings');
  await page.getByRole('button', { name: 'Sign Out' }).click();
  await page.getByRole('alertdialog').getByRole('button', { name: 'Sign Out' }).click();
  await expect(page).toHaveURL('/login');
  await expect
    .poll(async () => {
      try {
        return await page.evaluate(() => ({
          demoFlag: localStorage.getItem('resonance.demo_mode'),
          shim: '__RESONANCE_WEB_SHIM__' in window,
        }));
      } catch {
        // The demo exit reloads once to restore the real Tauri internals.
        return null;
      }
    })
    .toEqual({ demoFlag: null, shim: false });
});
