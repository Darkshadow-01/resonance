import { describe, it, expect, vi, beforeEach } from 'vitest';
import {
  downloadTrack,
  getDownloadedTracks,
  deleteDownload,
  clearCache,
  getStorageUsage,
  onDownloadProgress,
  wipeAllData,
  getMaxCacheSize,
  setMaxCacheSize,
  getDownloadTtl,
  setDownloadTtl,
  cleanupDownloads,
  type DownloadedTrack,
  type StorageUsage,
} from '../download';

const mockInvoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
}));

const mockListen = vi.fn();
vi.mock('@tauri-apps/api/event', () => ({
  listen: (...args: unknown[]) => mockListen(...args),
}));

describe('download service', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  describe('downloadTrack', () => {
    it('calls invoke with download_track command', async () => {
      mockInvoke.mockResolvedValue(undefined);
      await downloadTrack('track-123');
      expect(mockInvoke).toHaveBeenCalledWith('download_track', { trackId: 'track-123' });
    });
  });

  describe('getDownloadedTracks', () => {
    it('returns list of downloaded tracks', async () => {
      const mockTracks: DownloadedTrack[] = [
        {
          track_id: 'track-1',
          title: 'Song A',
          artist: 'Artist A',
          album: 'Album A',
          file_path: '/path/to/track1.mp3',
          file_size: 2048,
          downloaded_at: '2024-01-01T00:00:00Z',
        },
      ];
      mockInvoke.mockResolvedValue(mockTracks);
      const result = await getDownloadedTracks();
      expect(result).toEqual(mockTracks);
    });
  });

  describe('deleteDownload', () => {
    it('calls invoke with delete_download command', async () => {
      mockInvoke.mockResolvedValue(undefined);
      await deleteDownload('track-123');
      expect(mockInvoke).toHaveBeenCalledWith('delete_download', { trackId: 'track-123' });
    });
  });

  describe('clearCache', () => {
    it('calls invoke with clear_cache command', async () => {
      mockInvoke.mockResolvedValue(undefined);
      await clearCache();
      expect(mockInvoke).toHaveBeenCalledWith('clear_cache');
    });
  });

  describe('wipeAllData', () => {
    it('calls invoke with wipe_all_data command', async () => {
      mockInvoke.mockResolvedValue(undefined);
      await wipeAllData();
      expect(mockInvoke).toHaveBeenCalledWith('wipe_all_data');
    });
  });

  describe('getStorageUsage', () => {
    it('returns storage usage info', async () => {
      const mockUsage: StorageUsage = {
        cache_size_bytes: 2097152,
        track_count: 5,
      };
      mockInvoke.mockResolvedValue(mockUsage);
      const result = await getStorageUsage();
      expect(result).toEqual(mockUsage);
    });
  });

  // Ticket 15: cap/TTL/cleanup — the Settings fields are the only callers.
  describe('getMaxCacheSize', () => {
    it('calls invoke with get_max_cache_size and returns the bytes', async () => {
      mockInvoke.mockResolvedValue(5368709120);
      await expect(getMaxCacheSize()).resolves.toBe(5368709120);
      expect(mockInvoke).toHaveBeenCalledWith('get_max_cache_size');
    });
  });

  describe('setMaxCacheSize', () => {
    it('calls invoke with set_max_cache_size and camelCase bytes', async () => {
      mockInvoke.mockResolvedValue(undefined);
      await setMaxCacheSize(8589934592);
      expect(mockInvoke).toHaveBeenCalledWith('set_max_cache_size', { maxSizeBytes: 8589934592 });
    });
  });

  describe('getDownloadTtl', () => {
    it('calls invoke with get_download_ttl and returns the days', async () => {
      mockInvoke.mockResolvedValue(30);
      await expect(getDownloadTtl()).resolves.toBe(30);
      expect(mockInvoke).toHaveBeenCalledWith('get_download_ttl');
    });
  });

  describe('setDownloadTtl', () => {
    it('calls invoke with set_download_ttl and camelCase days', async () => {
      mockInvoke.mockResolvedValue(undefined);
      await setDownloadTtl(45);
      expect(mockInvoke).toHaveBeenCalledWith('set_download_ttl', { ttlDays: 45 });
    });
  });

  describe('cleanupDownloads', () => {
    it('calls invoke with cleanup_downloads and returns the removed count', async () => {
      mockInvoke.mockResolvedValue(7);
      await expect(cleanupDownloads()).resolves.toBe(7);
      expect(mockInvoke).toHaveBeenCalledWith('cleanup_downloads');
    });
  });

  describe('onDownloadProgress', () => {
    it('registers event listener and returns unlisten function', async () => {
      const unlistenFn = vi.fn();
      mockListen.mockResolvedValue(unlistenFn);

      const callback = vi.fn();
      const result = await onDownloadProgress(callback);

      expect(mockListen).toHaveBeenCalledWith('download-progress', expect.any(Function));
      expect(result).toBe(unlistenFn);
    });

    it('calls callback with progress data', async () => {
      let eventCallback: (event: { payload: unknown }) => void = vi.fn();
      mockListen.mockImplementation(
        async (_event: string, cb: (event: { payload: unknown }) => void) => {
          eventCallback = cb;
          return vi.fn();
        },
      );

      const callback = vi.fn();
      await onDownloadProgress(callback);

      const progressPayload = {
        track_id: 'track-1',
        bytes_downloaded: 512,
        total_bytes: 1024,
      };
      eventCallback({ payload: progressPayload });

      expect(callback).toHaveBeenCalledWith(progressPayload);
    });
  });
});
