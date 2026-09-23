import { describe, it, expect, vi, beforeEach } from 'vitest';

vi.useFakeTimers();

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

    it('has zero progress', () => {
      expect(store.albumsProcessed).toBe(0);
      expect(store.albumsTotal).toBe(0);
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

    it('resets progress counters', () => {
      store.startSync(10);
      expect(store.albumsProcessed).toBe(0);
      expect(store.albumsTotal).toBe(10);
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
    it('updates albumsProcessed', () => {
      store.startSync(10);
      store.updateProgress(5);
      expect(store.albumsProcessed).toBe(5);
    });

    it('calculates percent', () => {
      store.startSync(10);
      store.updateProgress(5);
      expect(store.percent).toBe(50);
    });

    it('rounds percent', () => {
      store.startSync(3);
      store.updateProgress(1);
      expect(store.percent).toBe(33);
    });

    it('does nothing when not syncing', () => {
      store.updateProgress(5);
      expect(store.albumsProcessed).toBe(0);
    });

    it('handles zero total', () => {
      store.startSync(0);
      store.updateProgress(5);
      expect(store.percent).toBe(0);
    });
  });

  describe('completeSync', () => {
    it('sets isSyncing to false', () => {
      store.startSync(10);
      store.completeSync();
      expect(store.isSyncing).toBe(false);
    });

    it('sets percent to 100', () => {
      store.startSync(10);
      store.updateProgress(5);
      store.completeSync();
      expect(store.percent).toBe(100);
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
    it('sets isSyncing to false', () => {
      store.startSync(10);
      store.failSync('network error');
      expect(store.isSyncing).toBe(false);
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
      expect(store.albumsProcessed).toBe(5);
      expect(store.albumsTotal).toBe(10);
    });
  });
});
