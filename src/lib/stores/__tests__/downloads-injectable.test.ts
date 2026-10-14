import { describe, it, expect, vi, beforeEach } from 'vitest';
import { DownloadStore, type DownloadsDependencies } from '../downloads.svelte';
import type { DownloadedTrack, DownloadProgress, StorageUsage } from '../../services/download';

function fakeDeps(overrides: Partial<DownloadsDependencies> = {}): DownloadsDependencies {
  return {
    downloadTrack: vi.fn().mockResolvedValue(undefined),
    getDownloadedTracks: vi.fn().mockResolvedValue([]),
    deleteDownload: vi.fn().mockResolvedValue(undefined),
    getStorageUsage: vi.fn().mockResolvedValue({ cache_size_bytes: 0, track_count: 0 }),
    clearCache: vi.fn().mockResolvedValue(undefined),
    onDownloadProgress: vi.fn().mockResolvedValue(vi.fn()),
    ...overrides,
  };
}

describe('DownloadStore (injectable)', () => {
  let deps: DownloadsDependencies;

  beforeEach(() => {
    vi.clearAllMocks();
    deps = fakeDeps();
  });

  describe('construction', () => {
    it('does not register event listeners', () => {
      new DownloadStore(deps);
      expect(deps.onDownloadProgress).not.toHaveBeenCalled();
    });

    it('starts with empty state', () => {
      const store = new DownloadStore(deps);
      expect(store.activeDownloads).toEqual([]);
      expect(store.downloadedTracks).toEqual([]);
      expect(store.storageUsage).toBeNull();
      expect(store.isDownloading).toBe(false);
    });
  });

  describe('init', () => {
    it('registers download-progress listener exactly once', async () => {
      const store = new DownloadStore(deps);
      await store.init();
      expect(deps.onDownloadProgress).toHaveBeenCalledTimes(1);
    });

    it('does not register duplicate listeners on second init', async () => {
      const store = new DownloadStore(deps);
      await store.init();
      await store.init();
      expect(deps.onDownloadProgress).toHaveBeenCalledTimes(1);
    });

    it('loads downloaded tracks and storage usage', async () => {
      const tracks: DownloadedTrack[] = [
        {
          track_id: 't1',
          title: 'Song',
          artist: 'Artist',
          album: 'Album',
          file_path: '/path',
          file_size: 1024,
          downloaded_at: '2024-01-01',
        },
      ];
      const usage: StorageUsage = { cache_size_bytes: 1024, track_count: 1 };
      deps.getDownloadedTracks = vi.fn().mockResolvedValue(tracks);
      deps.getStorageUsage = vi.fn().mockResolvedValue(usage);

      const store = new DownloadStore(deps);
      await store.init();

      expect(store.downloadedTracks).toEqual(tracks);
      expect(store.storageUsage).toEqual(usage);
    });
  });

  describe('destroy', () => {
    it('calls unlisten function', async () => {
      const unlistenFn = vi.fn();
      deps.onDownloadProgress = vi.fn().mockResolvedValue(unlistenFn);

      const store = new DownloadStore(deps);
      await store.init();
      store.destroy();

      expect(unlistenFn).toHaveBeenCalled();
    });

    it('allows re-init after destroy', async () => {
      const store = new DownloadStore(deps);
      await store.init();
      store.destroy();
      await store.init();

      expect(deps.onDownloadProgress).toHaveBeenCalledTimes(2);
    });
  });

  describe('downloadTrack', () => {
    it('adds track to active downloads', async () => {
      const store = new DownloadStore(deps);
      store.downloadTrack('track-1');

      expect(store.activeDownloads).toHaveLength(1);
      expect(store.activeDownloads[0]?.trackId).toBe('track-1');
    });

    it('calls deps.downloadTrack', async () => {
      const store = new DownloadStore(deps);
      await store.downloadTrack('track-1');
      expect(deps.downloadTrack).toHaveBeenCalledWith('track-1');
    });

    it('removes track from active after completion', async () => {
      const store = new DownloadStore(deps);
      await store.downloadTrack('track-1');
      expect(store.activeDownloads).toHaveLength(0);
    });

    it('refreshes after download', async () => {
      const store = new DownloadStore(deps);
      await store.downloadTrack('track-1');
      expect(deps.getDownloadedTracks).toHaveBeenCalled();
      expect(deps.getStorageUsage).toHaveBeenCalled();
    });

    it('never labels an untagged row with the raw track id', async () => {
      const store = new DownloadStore(deps);
      void store.downloadTrack('track-1');
      expect(store.activeDownloads[0]?.title).toBe('Untitled track');
      expect(store.activeDownloads[0]?.title).not.toBe('track-1');
    });

    it('keeps a supplied title verbatim', async () => {
      const store = new DownloadStore(deps);
      void store.downloadTrack('track-1', { title: ' So What ' });
      expect(store.activeDownloads[0]?.title).toBe('So What');
    });
  });

  describe('deleteDownload', () => {
    it('calls deps.deleteDownload and refreshes', async () => {
      const store = new DownloadStore(deps);
      await store.deleteDownload('track-1');
      expect(deps.deleteDownload).toHaveBeenCalledWith('track-1');
      expect(deps.getDownloadedTracks).toHaveBeenCalled();
    });
  });

  describe('clearCache', () => {
    it('calls deps.clearCache and refreshes', async () => {
      const store = new DownloadStore(deps);
      await store.clearCache();
      expect(deps.clearCache).toHaveBeenCalled();
      expect(deps.getDownloadedTracks).toHaveBeenCalled();
    });
  });

  describe('progress events', () => {
    it('updates activeDownloads on progress event', async () => {
      let progressCallback: (progress: DownloadProgress) => void = vi.fn();
      deps.onDownloadProgress = vi.fn().mockImplementation(async (cb) => {
        progressCallback = cb;
        return vi.fn();
      });

      const store = new DownloadStore(deps);
      await store.init();
      store.activeDownloads = [{ trackId: 't1', bytesDownloaded: 0, totalBytes: 1000 }];

      progressCallback({ track_id: 't1', bytes_downloaded: 500, total_bytes: 1000 });

      expect(store.activeDownloads[0]?.bytesDownloaded).toBe(500);
      expect(store.activeDownloads[0]?.totalBytes).toBe(1000);
    });

    it('does not update non-matching tracks', async () => {
      let progressCallback: (progress: DownloadProgress) => void = vi.fn();
      deps.onDownloadProgress = vi.fn().mockImplementation(async (cb) => {
        progressCallback = cb;
        return vi.fn();
      });

      const store = new DownloadStore(deps);
      await store.init();
      store.activeDownloads = [{ trackId: 't1', bytesDownloaded: 0, totalBytes: 1000 }];

      progressCallback({ track_id: 't2', bytes_downloaded: 500, total_bytes: 1000 });

      expect(store.activeDownloads[0]?.bytesDownloaded).toBe(0);
    });
  });

  describe('multiple instances', () => {
    it('does not interfere with each other', async () => {
      const store1 = new DownloadStore(deps);
      const store2 = new DownloadStore(deps);

      store1.activeDownloads = [{ trackId: 't1', bytesDownloaded: 100, totalBytes: 200 }];
      expect(store2.activeDownloads).toEqual([]);
    });
  });

  describe('getFilePath', () => {
    it('returns file path for matching track', () => {
      const store = new DownloadStore(deps);
      store.downloadedTracks = [
        {
          track_id: 't1',
          title: 'Song',
          artist: 'A',
          album: 'B',
          file_path: '/path/to/file.mp3',
          file_size: 1024,
          downloaded_at: '2024-01-01',
        },
      ];
      expect(store.getFilePath('t1')).toBe('/path/to/file.mp3');
    });

    it('returns null for non-matching track', () => {
      const store = new DownloadStore(deps);
      expect(store.getFilePath('nonexistent')).toBeNull();
    });
  });
});
