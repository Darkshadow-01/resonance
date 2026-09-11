import { describe, it, expect, vi, beforeEach } from 'vitest';
import { runSyncWithDeps } from '../sync-orchestrator';

vi.mock('../sync', () => ({
  triggerSync: vi.fn(),
}));

import { triggerSync } from '../sync';
const mockTriggerSync = vi.mocked(triggerSync);

interface FakeDeps {
  auth: {
    serverUrl: string | null;
    username: string | null;
    token: string | null;
    salt: string | null;
  };
  toast: {
    success: ReturnType<typeof vi.fn>;
    error: ReturnType<typeof vi.fn>;
  };
  syncProgress: {
    startSync: ReturnType<typeof vi.fn>;
    completeSync: ReturnType<typeof vi.fn>;
    failSync: ReturnType<typeof vi.fn>;
  };
}

function fakeDeps(overrides: Partial<FakeDeps> = {}): FakeDeps {
  return {
    auth: {
      serverUrl: 'http://localhost',
      username: 'admin',
      token: 'tok',
      salt: 'sa',
    },
    toast: {
      success: vi.fn(),
      error: vi.fn(),
    },
    syncProgress: {
      startSync: vi.fn(),
      completeSync: vi.fn(),
      failSync: vi.fn(),
    },
    ...overrides,
  };
}

describe('runSyncWithDeps', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('returns early when auth fields are missing', async () => {
    const deps = fakeDeps({
      auth: { serverUrl: null, username: 'a', token: 't', salt: 's' },
    });
    await runSyncWithDeps(deps);
    expect(mockTriggerSync).not.toHaveBeenCalled();
  });

  it('calls startSync before triggerSync', async () => {
    const deps = fakeDeps();
    mockTriggerSync.mockResolvedValue({ ok: true });

    await runSyncWithDeps(deps);

    expect(deps.syncProgress.startSync).toHaveBeenCalledOnce();
    expect(mockTriggerSync).toHaveBeenCalledOnce();
  });

  it('completes sync on success', async () => {
    const deps = fakeDeps();
    mockTriggerSync.mockResolvedValue({ ok: true });

    await runSyncWithDeps(deps);

    expect(deps.syncProgress.completeSync).toHaveBeenCalledOnce();
    expect(deps.toast.success).toHaveBeenCalledWith(
      'Sync complete',
      'Library updated successfully',
    );
  });

  it('calls onSuccess callback on success', async () => {
    const deps = fakeDeps();
    const onSuccess = vi.fn();
    mockTriggerSync.mockResolvedValue({ ok: true });

    await runSyncWithDeps(deps, { onSuccess });

    expect(onSuccess).toHaveBeenCalledOnce();
  });

  it('fails sync on API error', async () => {
    const deps = fakeDeps();
    mockTriggerSync.mockResolvedValue({ ok: false, error: 'network timeout' });

    await runSyncWithDeps(deps);

    expect(deps.syncProgress.failSync).toHaveBeenCalledWith('network timeout');
    expect(deps.toast.error).toHaveBeenCalledWith('Sync failed', 'Unable to update library');
  });

  it('fails sync when triggerSync throws', async () => {
    const deps = fakeDeps();
    mockTriggerSync.mockRejectedValue(new Error('connection refused'));

    await runSyncWithDeps(deps);

    expect(deps.syncProgress.failSync).toHaveBeenCalledWith('connection refused');
  });

  it('uses "Sync failed" for non-Error exceptions', async () => {
    const deps = fakeDeps();
    mockTriggerSync.mockRejectedValue('unknown');

    await runSyncWithDeps(deps);

    expect(deps.syncProgress.failSync).toHaveBeenCalledWith('Sync failed');
  });

  it('calls onError callback on failure', async () => {
    const deps = fakeDeps();
    const onError = vi.fn();
    mockTriggerSync.mockResolvedValue({ ok: false, error: 'fail' });

    await runSyncWithDeps(deps, { onError });

    expect(onError).toHaveBeenCalledWith('fail');
  });

  it('calls onError on exception', async () => {
    const deps = fakeDeps();
    const onError = vi.fn();
    mockTriggerSync.mockRejectedValue(new Error('boom'));

    await runSyncWithDeps(deps, { onError });

    expect(onError).toHaveBeenCalledWith('boom');
  });

  it('does not call failSync when sync succeeds', async () => {
    const deps = fakeDeps();
    mockTriggerSync.mockResolvedValue({ ok: true });

    await runSyncWithDeps(deps);

    expect(deps.syncProgress.failSync).not.toHaveBeenCalled();
    expect(deps.toast.error).not.toHaveBeenCalled();
  });

  it('handles result with no error message', async () => {
    const deps = fakeDeps();
    mockTriggerSync.mockResolvedValue({ ok: false });

    await runSyncWithDeps(deps);

    expect(deps.syncProgress.failSync).toHaveBeenCalledWith('Unknown error');
  });

  it('calls async onSuccess', async () => {
    const deps = fakeDeps();
    const onSuccess = vi.fn().mockResolvedValue(undefined);
    mockTriggerSync.mockResolvedValue({ ok: true });

    await runSyncWithDeps(deps, { onSuccess });

    expect(onSuccess).toHaveBeenCalledOnce();
  });
});
