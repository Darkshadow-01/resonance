import { describe, it, expect, vi, beforeEach } from 'vitest';

const { mockInvoke, mockShowToast, mockStartSync, mockCompleteSync, mockFailSync } = vi.hoisted(
  () => ({
    mockInvoke: vi.fn(),
    mockShowToast: vi.fn(),
    mockStartSync: vi.fn(),
    mockCompleteSync: vi.fn(),
    mockFailSync: vi.fn(),
  }),
);

vi.mock('@tauri-apps/api/core', () => ({
  invoke: mockInvoke,
}));

vi.mock('$lib/stores/toast.svelte', () => ({
  toast: { showToast: mockShowToast },
}));

vi.mock('$lib/stores/sync-progress.svelte', () => ({
  syncProgress: {
    startSync: mockStartSync,
    completeSync: mockCompleteSync,
    failSync: mockFailSync,
  },
}));

vi.mock('$lib/stores/auth.svelte', () => ({
  auth: {
    serverUrl: 'http://localhost',
    username: 'admin',
    token: 'tok',
    salt: 'sa',
  },
}));

import { runSync, runFullSync, cancelSync } from '../sync';
import { auth } from '$lib/stores/auth.svelte';

describe('runSync', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    auth.serverUrl = 'http://localhost';
    auth.username = 'admin';
    auth.token = 'tok';
    auth.salt = 'sa';
  });

  it('returns early when auth fields are missing', async () => {
    auth.serverUrl = null;
    await runSync();
    expect(mockInvoke).not.toHaveBeenCalled();
  });

  it('calls startSync before invoke', async () => {
    mockInvoke.mockResolvedValue(undefined);
    await runSync();
    expect(mockStartSync).toHaveBeenCalledOnce();
    // Sync means the incremental run — the full resync is opt-in.
    expect(mockInvoke).toHaveBeenCalledWith('run_delta_sync');
  });

  it('completes sync on success', async () => {
    mockInvoke.mockResolvedValue(undefined);
    await runSync();
    expect(mockCompleteSync).toHaveBeenCalledOnce();
    expect(mockShowToast).toHaveBeenCalledWith({
      type: 'success',
      title: 'Sync complete',
      message: 'Library updated successfully',
    });
  });

  it('calls onSuccess callback on success', async () => {
    const onSuccess = vi.fn();
    mockInvoke.mockResolvedValue(undefined);
    await runSync({ onSuccess });
    expect(onSuccess).toHaveBeenCalledOnce();
  });

  it('fails sync on API error', async () => {
    mockInvoke.mockRejectedValue('network timeout');
    await runSync();
    expect(mockFailSync).toHaveBeenCalledWith('network timeout');
    expect(mockShowToast).toHaveBeenCalledWith({
      type: 'error',
      title: 'Sync failed',
      message: 'Unable to update library',
    });
  });

  it('fails sync when invoke throws Error', async () => {
    mockInvoke.mockRejectedValue(new Error('connection refused'));
    await runSync();
    expect(mockFailSync).toHaveBeenCalledWith('connection refused');
  });

  it('uses String(error) for non-Error exceptions', async () => {
    mockInvoke.mockRejectedValue('unknown');
    await runSync();
    expect(mockFailSync).toHaveBeenCalledWith('unknown');
  });

  it('calls onError callback on failure', async () => {
    const onError = vi.fn();
    mockInvoke.mockRejectedValue('fail');
    await runSync({ onError });
    expect(onError).toHaveBeenCalledWith('fail');
  });

  it('calls onError on exception', async () => {
    const onError = vi.fn();
    mockInvoke.mockRejectedValue(new Error('boom'));
    await runSync({ onError });
    expect(onError).toHaveBeenCalledWith('boom');
  });

  it('does not call failSync when sync succeeds', async () => {
    mockInvoke.mockResolvedValue(undefined);
    await runSync();
    expect(mockFailSync).not.toHaveBeenCalled();
    expect(mockShowToast).toHaveBeenCalledTimes(1);
  });

  it('calls async onSuccess', async () => {
    const onSuccess = vi.fn().mockResolvedValue(undefined);
    mockInvoke.mockResolvedValue(undefined);
    await runSync({ onSuccess });
    expect(onSuccess).toHaveBeenCalledOnce();
  });
});

describe('runFullSync', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    auth.serverUrl = 'http://localhost';
    auth.username = 'admin';
    auth.token = 'tok';
    auth.salt = 'sa';
  });

  it('invokes the full-resync command, not the delta one', async () => {
    mockInvoke.mockResolvedValue(undefined);
    await runFullSync();
    expect(mockInvoke).toHaveBeenCalledWith('start_sync');
    expect(mockInvoke).not.toHaveBeenCalledWith('run_delta_sync');
  });

  it('completes and reports success like the delta run', async () => {
    mockInvoke.mockResolvedValue(undefined);
    await runFullSync();
    expect(mockCompleteSync).toHaveBeenCalledOnce();
    expect(mockShowToast).toHaveBeenCalledWith({
      type: 'success',
      title: 'Sync complete',
      message: 'Library updated successfully',
    });
  });

  it('reports failure through onError', async () => {
    const onError = vi.fn();
    mockInvoke.mockRejectedValue(new Error('server unreachable'));
    await runFullSync({ onError });
    expect(onError).toHaveBeenCalledWith('server unreachable');
    expect(mockFailSync).toHaveBeenCalledWith('server unreachable');
  });
});

describe('cancellation', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    auth.serverUrl = 'http://localhost';
    auth.username = 'admin';
    auth.token = 'tok';
    auth.salt = 'sa';
  });

  it('cancelSync asks the backend to stop the in-flight run', async () => {
    mockInvoke.mockResolvedValue(undefined);
    await cancelSync();
    expect(mockInvoke).toHaveBeenCalledWith('start_sync', { cancel: true });
  });

  it('cancelSync swallows a failure (nothing to cancel, run already settled)', async () => {
    mockInvoke.mockRejectedValue(new Error('no run in flight'));
    await expect(cancelSync()).resolves.toBeUndefined();
  });

  it('a cancelled run closes the bar without a toast or callbacks', async () => {
    // Backend shape: AppError serializes as { type, message }.
    mockInvoke.mockRejectedValue({ type: 'System', message: 'Sync cancelled' });
    const onSuccess = vi.fn();
    const onError = vi.fn();

    await runSync({ onSuccess, onError });

    expect(mockFailSync).toHaveBeenCalledWith('');
    expect(mockCompleteSync).not.toHaveBeenCalled();
    expect(mockShowToast).not.toHaveBeenCalled();
    expect(onSuccess).not.toHaveBeenCalled();
    expect(onError).not.toHaveBeenCalled();
  });

  it('still matches the Display form of the cancellation error', async () => {
    mockInvoke.mockRejectedValue('System error: Sync cancelled');
    await runSync();
    expect(mockFailSync).toHaveBeenCalledWith('');
    expect(mockShowToast).not.toHaveBeenCalled();
  });

  it('a real failure still surfaces a toast and onError', async () => {
    mockInvoke.mockRejectedValue({ type: 'Network', message: 'Connection failed' });
    const onError = vi.fn();

    await runSync({ onError });

    expect(mockFailSync).toHaveBeenCalledWith('Connection failed');
    expect(mockShowToast).toHaveBeenCalledWith({
      type: 'error',
      title: 'Sync failed',
      message: 'Unable to update library',
    });
    expect(onError).toHaveBeenCalledWith('Connection failed');
  });
});
