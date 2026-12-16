import { describe, it, expect, vi, beforeEach } from 'vitest';

const { mockListen, mockInvoke } = vi.hoisted(() => ({
  mockListen: vi.fn(),
  mockInvoke: vi.fn(),
}));

vi.mock('@tauri-apps/api/core', () => ({
  invoke: mockInvoke,
}));

vi.mock('@tauri-apps/api/event', () => ({
  listen: (...args: unknown[]) => mockListen(...args),
}));

vi.mock('$lib/stores/toast.svelte', () => ({
  toast: { showToast: vi.fn() },
}));

vi.mock('$lib/stores/sync-progress.svelte', () => ({
  syncProgress: {
    startSync: vi.fn(),
    completeSync: vi.fn(),
    failSync: vi.fn(),
    updateProgress: vi.fn(),
  },
}));

vi.mock('$lib/stores/auth.svelte', () => ({
  auth: { serverUrl: null, username: null, token: null, salt: null },
}));

import { onSyncProgress, applySyncProgress, type SyncProgressEvent } from '../sync';
import { syncProgress } from '$lib/stores/sync-progress.svelte';

describe('onSyncProgress', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('listens on sync-progress and resolves the unlisten function', async () => {
    const unlisten = vi.fn();
    mockListen.mockResolvedValue(unlisten);

    const result = await onSyncProgress(() => {});

    expect(mockListen).toHaveBeenCalledWith('sync-progress', expect.any(Function));
    expect(result).toBe(unlisten);
  });

  it('delivers the structured payload — no string parsing involved', async () => {
    let eventCallback: (event: { payload: SyncProgressEvent }) => void = () => {};
    mockListen.mockImplementation(
      async (_event: string, cb: (event: { payload: SyncProgressEvent }) => void) => {
        eventCallback = cb;
        return vi.fn();
      },
    );

    const callback = vi.fn();
    await onSyncProgress(callback);

    const payload: SyncProgressEvent = {
      phase: 'tracks',
      completed: 12,
      total: 300,
      message: 'Syncing Tracks...',
    };
    eventCallback({ payload });

    expect(callback).toHaveBeenCalledWith(payload);
    expect(callback.mock.calls[0]![0]).toMatchObject({ completed: 12, total: 300 });
  });
});

describe('applySyncProgress (listener → store routing)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('forwards an in-progress phase with its counts and phase name', () => {
    applySyncProgress({
      phase: 'tracks',
      completed: 12,
      total: 30,
      message: 'Syncing Tracks...',
    });

    expect(syncProgress.updateProgress).toHaveBeenCalledWith(12, 30, 'tracks');
    expect(syncProgress.completeSync).not.toHaveBeenCalled();
    expect(syncProgress.failSync).not.toHaveBeenCalled();
  });

  it('drops terminal complete events — runSync stays the only completer', () => {
    applySyncProgress({ phase: 'complete', completed: 1, total: 1, message: 'Sync Complete' });

    expect(syncProgress.updateProgress).not.toHaveBeenCalled();
    expect(syncProgress.completeSync).not.toHaveBeenCalled();
    expect(syncProgress.failSync).not.toHaveBeenCalled();
  });

  it('drops terminal error events — the failure is not fired twice', () => {
    applySyncProgress({
      phase: 'error',
      completed: 4,
      total: 10,
      message: 'Database error: no such table: artists',
    });

    expect(syncProgress.updateProgress).not.toHaveBeenCalled();
    expect(syncProgress.completeSync).not.toHaveBeenCalled();
    expect(syncProgress.failSync).not.toHaveBeenCalled();
  });
});
