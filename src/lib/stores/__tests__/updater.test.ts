// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach } from 'vitest';

vi.mock('@tauri-apps/plugin-updater', () => ({ check: vi.fn() }));
vi.mock('@tauri-apps/plugin-process', () => ({ relaunch: vi.fn() }));

import { check } from '@tauri-apps/plugin-updater';
import { relaunch } from '@tauri-apps/plugin-process';
import { UpdaterStore } from '../updater.svelte';

const mockedCheck = vi.mocked(check);
const mockedRelaunch = vi.mocked(relaunch);

function withTauri() {
  (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {};
}

describe('updater store', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
    delete (window as unknown as Record<string, unknown>).__RESONANCE_WEB_SHIM__;
    delete (window as unknown as Record<string, unknown>).__TAURI_SHIM__;
  });

  it('is inert without the desktop bridge, and says so only when asked manually', async () => {
    const store = new UpdaterStore();
    expect(await store.check()).toBe(false);
    expect(store.status).toBe('idle');

    expect(await store.check({ manual: true })).toBe(false);
    expect(store.status).toBe('error');
    expect(store.error).toMatch(/desktop app/i);
    expect(mockedCheck).not.toHaveBeenCalled();
  });

  it('does not run in the web shim or under the e2e fixture shim', async () => {
    withTauri();
    (window as unknown as Record<string, unknown>).__RESONANCE_WEB_SHIM__ = true;
    expect(await new UpdaterStore().check()).toBe(false);

    delete (window as unknown as Record<string, unknown>).__RESONANCE_WEB_SHIM__;
    (window as unknown as Record<string, unknown>).__TAURI_SHIM__ = { unmatchedCommands: [] };
    expect(await new UpdaterStore().check()).toBe(false);
    expect(mockedCheck).not.toHaveBeenCalled();
  });

  it('reports a newer version and installs the pending update', async () => {
    withTauri();
    const downloadAndInstall = vi.fn(async (onEvent: (e: unknown) => void) => {
      onEvent({ event: 'Started', data: { contentLength: 100 } });
      onEvent({ event: 'Progress', data: { chunkLength: 50 } });
      onEvent({ event: 'Finished', data: {} });
    });
    mockedCheck.mockResolvedValue({ version: '0.1.1', body: 'notes', downloadAndInstall } as never);

    const store = new UpdaterStore();
    expect(await store.check()).toBe(true);
    expect(store.available).toEqual({ version: '0.1.1', notes: 'notes' });

    await store.install();
    expect(downloadAndInstall).toHaveBeenCalledOnce();
    expect(store.progress).toBe(100);
    expect(mockedRelaunch).toHaveBeenCalledOnce();
  });

  it('checks once per launch unless asked manually', async () => {
    withTauri();
    mockedCheck.mockResolvedValue(null as never);
    const store = new UpdaterStore();

    expect(await store.check()).toBe(false);
    expect(await store.check()).toBe(false);
    expect(mockedCheck).toHaveBeenCalledTimes(1);

    await store.check({ manual: true });
    expect(mockedCheck).toHaveBeenCalledTimes(2);
    expect(store.checked).toBe(true);
  });
});
