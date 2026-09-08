import { describe, it, expect, vi, beforeEach } from 'vitest';
import {
  downloadTrack,
  cancelDownload,
  getDownloadStatus,
  isTrackDownloaded,
  getDownloadedTracks,
  deleteDownload,
  getCacheSize,
  clearCache,
  getStorageUsage,
  getLruTracks,
  onDownloadProgress,
  type DownloadStatusInfo,
  type DownloadedTrack,
  type StorageUsage,
  type LruTrack,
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

  describe('cancelDownload', () => {
    it('calls invoke with cancel_download command', async () => {
      mockInvoke.mockResolvedValue(undefined);
      await cancelDownload('track-123');
      expect(mockInvoke).toHaveBeenCalledWith('cancel_download', { trackId: 'track-123' });
    });
  });

  describe('getDownloadStatus', () => {
    it('returns download status list', async () => {
      const mockStatus: DownloadStatusInfo[] = [
        {
          track_id: 'track-1',
          status: 'completed',
          file_path: '/path/to/track1.mp3',
          file_size: 1024,
        },
      ];
      mockInvoke.mockResolvedValue(mockStatus);
      const result = await getDownloadStatus();
      expect(result).toEqual(mockStatus);
      expect(mockInvoke).toHaveBeenCalledWith('get_download_status');
    });
  });

  describe('isTrackDownloaded', () => {
    it('returns true when track is downloaded', async () => {
      mockInvoke.mockResolvedValue(true);
      const result = await isTrackDownloaded('track-123');
      expect(result).toBe(true);
      expect(mockInvoke).toHaveBeenCalledWith('is_track_downloaded', { trackId: 'track-123' });
    });

    it('returns false when track is not downloaded', async () => {
      mockInvoke.mockResolvedValue(false);
      const result = await isTrackDownloaded('track-123');
      expect(result).toBe(false);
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

  describe('getCacheSize', () => {
    it('returns cache size in bytes', async () => {
      mockInvoke.mockResolvedValue(1048576);
      const result = await getCacheSize();
      expect(result).toBe(1048576);
      expect(mockInvoke).toHaveBeenCalledWith('get_cache_size');
    });
  });

  describe('clearCache', () => {
    it('calls invoke with clear_cache command', async () => {
      mockInvoke.mockResolvedValue(undefined);
      await clearCache();
      expect(mockInvoke).toHaveBeenCalledWith('clear_cache');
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

  describe('getLruTracks', () => {
    it('returns LRU tracks for eviction', async () => {
      const mockTracks: LruTrack[] = [
        { track_id: 'track-1', file_path: '/path/to/track1.mp3', file_size: 1024 },
      ];
      mockInvoke.mockResolvedValue(mockTracks);
      const result = await getLruTracks(10);
      expect(result).toEqual(mockTracks);
      expect(mockInvoke).toHaveBeenCalledWith('get_lru_tracks', { count: 10 });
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
