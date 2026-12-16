import { describe, it, expect, vi, beforeEach, afterAll } from 'vitest';

vi.useFakeTimers();
afterAll(() => vi.useRealTimers());

const { SyncProgressStore } = await import('../sync-progress.svelte');

describe('SyncProgressStore', () => {
  let store: InstanceType<typeof SyncProgressStore>;

  beforeEach(() => {
    store = new SyncProgressStore();
  });

  describe('initial state', () => {
    it('is not syncing', () => {
      expect(store.isSyncing).toBe(false);
    });

    it('has phase-generic zero counters (no album-specific fields)', () => {
      expect(store.phase).toBeNull();
      expect(store.processed).toBe(0);
      expect(store.total).toBe(0);
      expect(store.percent).toBe(0);
    });

    it('has no last sync time', () => {
      expect(store.lastSyncedAt).toBeNull();
    });

    it('has no error', () => {
      expect(store.error).toBeNull();
    });
  });

  describe('startSync', () => {
    it('sets isSyncing to true', () => {
      store.startSync(10);
      expect(store.isSyncing).toBe(true);
    });

    it('resets the counters and the active phase', () => {
      store.startSync(10);
      expect(store.phase).toBeNull();
      expect(store.processed).toBe(0);
      expect(store.total).toBe(10);
      expect(store.percent).toBe(0);
    });

    it('clears error', () => {
      store.failSync('old error');
      store.startSync(5);
      expect(store.error).toBeNull();
    });

    it('preserves lastSyncedAt', () => {
      vi.setSystemTime(new Date('2024-01-01'));
      store.startSync(0);
      store.completeSync();
      const prevTime = store.lastSyncedAt;

      vi.setSystemTime(new Date('2024-01-02'));
      store.startSync(0);
      expect(store.lastSyncedAt).toBe(prevTime);
    });
  });

  describe('updateProgress', () => {
    it('applies an explicit total and names the active phase', () => {
      store.startSync();
      store.updateProgress(3, 12, 'artists');
      expect(store.phase).toBe('artists');
      expect(store.processed).toBe(3);
      expect(store.total).toBe(12);
      expect(store.percent).toBe(25);
    });

    it('keeps the current total when one is omitted', () => {
      store.startSync();
      store.updateProgress(0, 12, 'artists');
      store.updateProgress(6);
      expect(store.phase).toBe('artists');
      expect(store.processed).toBe(6);
      expect(store.total).toBe(12);
      expect(store.percent).toBe(50);
    });

    it('restarts the total when the phase changes (totals are per phase)', () => {
      store.startSync();
      store.updateProgress(12, 12, 'artists');
      store.updateProgress(0, 40, 'albums');
      expect(store.phase).toBe('albums');
      expect(store.processed).toBe(0);
      expect(store.total).toBe(40);
      expect(store.percent).toBe(0);
    });

    it('rounds the per-phase percent', () => {
      store.startSync();
      store.updateProgress(1, 3, 'albums');
      expect(store.percent).toBe(33);
    });

    it('clamps the percent to 100 when processed exceeds total', () => {
      store.startSync();
      store.updateProgress(401, 400, 'albums');
      expect(store.percent).toBe(100);
    });

    it('clamps the percent to 0 for a negative count', () => {
      store.startSync();
      store.updateProgress(-5, 10, 'albums');
      expect(store.percent).toBe(0);
    });

    it('a total of 0 means unknown/no work: percent stays 0 (never a 0-of-0 ratio)', () => {
      store.startSync();
      store.updateProgress(0, 0, 'artists');
      expect(store.phase).toBe('artists');
      expect(store.processed).toBe(0);
      expect(store.total).toBe(0);
      expect(store.percent).toBe(0);

      // Mid-phase unknown total (server omitted album counts).
      store.updateProgress(7, 0, 'albums');
      expect(store.total).toBe(0);
      expect(store.processed).toBe(7);
      expect(store.percent).toBe(0);
    });

    it('ignores terminal complete/error phases — completion stays with runSync', () => {
      store.startSync();
      store.updateProgress(5, 10, 'albums');

      store.updateProgress(1, 1, 'complete');
      expect(store.isSyncing).toBe(true);
      expect(store.phase).toBe('albums');
      expect(store.processed).toBe(5);
      expect(store.total).toBe(10);
      expect(store.percent).toBe(50);
      expect(store.lastSyncedAt).toBeNull();

      store.updateProgress(9, 9, 'error');
      expect(store.isSyncing).toBe(true);
      expect(store.error).toBeNull();
      expect(store.phase).toBe('albums');
    });

    it('does nothing when not syncing', () => {
      store.updateProgress(5, 10, 'albums');
      expect(store.isSyncing).toBe(false);
      expect(store.phase).toBeNull();
      expect(store.processed).toBe(0);
      expect(store.total).toBe(0);
    });
  });

  describe('completeSync', () => {
    it('sets isSyncing to false and marks the phase complete', () => {
      store.startSync(10);
      store.completeSync();
      expect(store.isSyncing).toBe(false);
      expect(store.phase).toBe('complete');
    });

    it('sets percent to 100', () => {
      store.startSync(10);
      store.updateProgress(5);
      store.completeSync();
      expect(store.percent).toBe(100);
      expect(store.processed).toBe(10);
    });

    it('sets lastSyncedAt', () => {
      const before = Date.now();
      store.startSync(10);
      store.completeSync();
      expect(store.lastSyncedAt).toBeGreaterThanOrEqual(before);
    });

    it('clears error', () => {
      store.failSync('error');
      store.startSync(10);
      store.completeSync();
      expect(store.error).toBeNull();
    });
  });

  describe('failSync', () => {
    it('sets isSyncing to false and marks the phase failed', () => {
      store.startSync(10);
      store.failSync('network error');
      expect(store.isSyncing).toBe(false);
      expect(store.phase).toBe('error');
    });

    it('sets error message', () => {
      store.startSync(10);
      store.failSync('network error');
      expect(store.error).toBe('network error');
    });

    it('preserves progress', () => {
      store.startSync(10);
      store.updateProgress(5);
      store.failSync('error');
      expect(store.processed).toBe(5);
      expect(store.total).toBe(10);
    });
  });
});
