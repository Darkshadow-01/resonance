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

import { runSync } from '../sync';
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
    expect(mockInvoke).toHaveBeenCalledWith('start_sync');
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
