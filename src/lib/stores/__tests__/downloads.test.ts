import { describe, it, expect, vi, beforeEach } from 'vitest';
import { DownloadStore } from '../downloads.svelte';
import type { DownloadsDependencies } from '../downloads.svelte';

const mockInvoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
}));

const mockListen = vi.fn();
vi.mock('@tauri-apps/api/event', () => ({
  listen: (...args: unknown[]) => mockListen(...args),
}));

function legacyDeps(): DownloadsDependencies {
  return {
    downloadTrack: (id: string) => mockInvoke('download_track', { trackId: id }),
    getDownloadedTracks: () => mockInvoke('get_downloaded_tracks'),
    deleteDownload: (id: string) => mockInvoke('delete_download', { trackId: id }),
    getStorageUsage: () => mockInvoke('get_storage_usage'),
    clearCache: () => mockInvoke('clear_cache'),
    onDownloadProgress: (
      cb: (p: { track_id: string; bytes_downloaded: number; total_bytes: number }) => void,
    ) =>
      mockListen('download-progress', (event: { payload: unknown }) =>
        cb(event.payload as { track_id: string; bytes_downloaded: number; total_bytes: number }),
      ),
  };
}

describe('DownloadStore', () => {
  let store: DownloadStore;

  beforeEach(() => {
    vi.clearAllMocks();
    store = new DownloadStore(legacyDeps());
  });

  describe('initial state', () => {
    it('starts with empty active downloads', () => {
      expect(store.activeDownloads).toEqual([]);
    });

    it('starts with empty downloaded tracks', () => {
      expect(store.downloadedTracks).toEqual([]);
    });

    it('starts with null storage usage', () => {
      expect(store.storageUsage).toBeNull();
    });

    it('is not downloading initially', () => {
      expect(store.isDownloading).toBe(false);
    });
  });

  describe('init', () => {
    it('loads downloaded tracks and storage usage', async () => {
      mockListen.mockResolvedValue(vi.fn());
      mockInvoke
        .mockResolvedValueOnce([])
        .mockResolvedValueOnce({ cache_size_bytes: 0, track_count: 0 });

      await store.init();

      expect(store.downloadedTracks).toEqual([]);
      expect(store.storageUsage).toEqual({ cache_size_bytes: 0, track_count: 0 });
    });

    it('registers download progress listener', async () => {
      mockListen.mockResolvedValue(vi.fn());
      mockInvoke.mockResolvedValueOnce([]).mockResolvedValueOnce(null);

      await store.init();

      expect(mockListen).toHaveBeenCalledWith('download-progress', expect.any(Function));
    });
  });

  describe('downloadTrack', () => {
    it('adds track to active downloads', async () => {
      mockListen.mockResolvedValue(vi.fn());
      mockInvoke
        .mockResolvedValueOnce(undefined) // download_track
        .mockResolvedValueOnce([]) // refresh downloaded tracks
        .mockResolvedValueOnce(null); // refresh storage

      store.downloadTrack('track-1');

      expect(store.activeDownloads).toHaveLength(1);
      expect(store.activeDownloads[0]?.trackId).toBe('track-1');
    });

    it('removes track from active after completion', async () => {
      mockListen.mockResolvedValue(vi.fn());
      mockInvoke
        .mockResolvedValueOnce(undefined) // download_track
        .mockResolvedValueOnce([]) // refresh downloaded tracks
        .mockResolvedValueOnce(null); // refresh storage

      await store.downloadTrack('track-1');

      expect(store.activeDownloads).toHaveLength(0);
    });

    it('reports downloading state', async () => {
      mockListen.mockResolvedValue(vi.fn());
      mockInvoke
        .mockResolvedValueOnce(undefined)
        .mockResolvedValueOnce([])
        .mockResolvedValueOnce(null);

      expect(store.isDownloading).toBe(false);

      const promise = store.downloadTrack('track-1');
      expect(store.isDownloading).toBe(true);

      await promise;
      expect(store.isDownloading).toBe(false);
    });
  });

  describe('deleteDownload', () => {
    it('removes track and refreshes lists', async () => {
      mockListen.mockResolvedValue(vi.fn());
      mockInvoke
        .mockResolvedValueOnce([]) // init downloaded tracks
        .mockResolvedValueOnce(null) // init storage
        .mockResolvedValueOnce(undefined) // delete
        .mockResolvedValueOnce([]) // refresh downloaded tracks
        .mockResolvedValueOnce(null); // refresh storage

      await store.init();
      await store.deleteDownload('track-1');

      expect(mockInvoke).toHaveBeenCalledWith('delete_download', { trackId: 'track-1' });
    });
  });

  describe('clearCache', () => {
    it('clears cache and refreshes lists', async () => {
      mockListen.mockResolvedValue(vi.fn());
      mockInvoke
        .mockResolvedValueOnce([]) // init downloaded tracks
        .mockResolvedValueOnce(null) // init storage
        .mockResolvedValueOnce(undefined) // clear cache
        .mockResolvedValueOnce([]) // refresh downloaded tracks
        .mockResolvedValueOnce(null); // refresh storage

      await store.init();
      await store.clearCache();

      expect(mockInvoke).toHaveBeenCalledWith('clear_cache');
    });
  });

  describe('updateProgress', () => {
    it('updates bytes for matching track', async () => {
      mockListen.mockResolvedValue(vi.fn());
      let progressCallback: (event: { payload: unknown }) => void = vi.fn();
      mockListen.mockImplementation(
        async (_event: string, cb: (event: { payload: unknown }) => void) => {
          progressCallback = cb;
          return vi.fn();
        },
      );
      mockInvoke
        .mockResolvedValueOnce([]) // init downloaded tracks
        .mockResolvedValueOnce(null); // init storage

      await store.init();
      store.activeDownloads = [{ trackId: 'track-1', bytesDownloaded: 0, totalBytes: 1000 }];

      progressCallback({
        payload: { track_id: 'track-1', bytes_downloaded: 500, total_bytes: 1000 },
      });

      expect(store.activeDownloads[0]?.bytesDownloaded).toBe(500);
      expect(store.activeDownloads[0]?.totalBytes).toBe(1000);
    });

    it('does not update non-matching track', async () => {
      mockListen.mockResolvedValue(vi.fn());
      let progressCallback: (event: { payload: unknown }) => void = vi.fn();
      mockListen.mockImplementation(
        async (_event: string, cb: (event: { payload: unknown }) => void) => {
          progressCallback = cb;
          return vi.fn();
        },
      );
      mockInvoke.mockResolvedValueOnce([]).mockResolvedValueOnce(null);

      await store.init();
      store.activeDownloads = [{ trackId: 'track-1', bytesDownloaded: 0, totalBytes: 1000 }];

      progressCallback({
        payload: { track_id: 'track-2', bytes_downloaded: 500, total_bytes: 1000 },
      });

      expect(store.activeDownloads[0]?.bytesDownloaded).toBe(0);
    });
  });

  describe('destroy', () => {
    it('calls unlisten function', async () => {
      const unlistenFn = vi.fn();
      mockListen.mockResolvedValue(unlistenFn);
      mockInvoke.mockResolvedValueOnce([]).mockResolvedValueOnce(null);

      await store.init();
      store.destroy();

      expect(unlistenFn).toHaveBeenCalled();
    });

    it('sets unlisten to null after destroy', async () => {
      mockListen.mockResolvedValue(vi.fn());
      mockInvoke.mockResolvedValueOnce([]).mockResolvedValueOnce(null);

      await store.init();
      store.destroy();

      expect(store['unlisten']).toBeNull();
    });

    it('unlistens a late-resolving listener instead of keeping it', async () => {
      let resolveListen!: (fn: () => void) => void;
      mockListen.mockReturnValue(
        new Promise<() => void>((resolve) => {
          resolveListen = resolve;
        }),
      );
      const unlistenFn = vi.fn();

      const starting = store.startProgress();
      store.destroy();
      resolveListen(unlistenFn);
      await starting;

      // The 3 s race timer can lose after destroy; the late listener must be
      // unlistened, not parked on the dead instance.
      expect(unlistenFn).toHaveBeenCalled();
      expect(store['unlisten']).toBeNull();
    });
  });
});
