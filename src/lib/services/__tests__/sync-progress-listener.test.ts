import { describe, it, expect, vi, beforeEach } from 'vitest';

// The listener pipeline only needs the store; keep the Tauri/auth/toast
// imports of services/sync hermetic like the sibling service tests.
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn() }));
vi.mock('$lib/stores/toast.svelte', () => ({ toast: { showToast: vi.fn() } }));
vi.mock('$lib/stores/auth.svelte', () => ({
  auth: { serverUrl: null, username: null, token: null, salt: null },
}));

import { applySyncProgress } from '../sync';
import { syncProgress } from '$lib/stores/sync-progress.svelte';

describe('applySyncProgress → SyncProgressStore (real listener pipeline)', () => {
  beforeEach(() => {
    syncProgress.startSync();
  });

  it('ticks counts, phase and per-phase percent for in-progress events', () => {
    applySyncProgress({
      phase: 'artists',
      completed: 6,
      total: 12,
      message: 'Syncing Artists...',
    });

    expect(syncProgress.isSyncing).toBe(true);
    expect(syncProgress.phase).toBe('artists');
    expect(syncProgress.processed).toBe(6);
    expect(syncProgress.total).toBe(12);
    expect(syncProgress.percent).toBe(50);
  });

  it('restarts the total when the phase changes', () => {
    applySyncProgress({ phase: 'artists', completed: 3, total: 3 });
    applySyncProgress({ phase: 'albums', completed: 0, total: 40 });

    expect(syncProgress.phase).toBe('albums');
    expect(syncProgress.total).toBe(40);
    expect(syncProgress.percent).toBe(0);
  });

  it('never completes the run from a terminal complete event (no double completion)', () => {
    applySyncProgress({ phase: 'artists', completed: 3, total: 3 });
    applySyncProgress({ phase: 'complete', completed: 1, total: 1, message: 'Sync Complete' });

    // runSync's completeSync() is still the only thing that can finish the run.
    expect(syncProgress.isSyncing).toBe(true);
    expect(syncProgress.phase).toBe('artists');
    expect(syncProgress.lastSyncedAt).toBeNull();

    syncProgress.completeSync(); // what runSync does when start_sync resolves
    expect(syncProgress.isSyncing).toBe(false);
    expect(syncProgress.phase).toBe('complete');
    expect(syncProgress.percent).toBe(100);
  });

  it('never fails the run from a terminal error event, and never stores its diagnostic', () => {
    applySyncProgress({ phase: 'albums', completed: 4, total: 10 });
    applySyncProgress({
      phase: 'error',
      completed: 4,
      total: 10,
      message: 'Database error: no such table: artists',
    });

    expect(syncProgress.isSyncing).toBe(true);
    expect(syncProgress.error).toBeNull();
    expect(syncProgress.phase).toBe('albums');
    expect(syncProgress.processed).toBe(4);
    expect(syncProgress.total).toBe(10);
  });

  it('ignores progress events that arrive outside a run', () => {
    syncProgress.completeSync();
    applySyncProgress({ phase: 'artists', completed: 1, total: 2 });

    expect(syncProgress.phase).toBe('complete');
    expect(syncProgress.processed).toBe(0);
    expect(syncProgress.total).toBe(0);
  });
});
