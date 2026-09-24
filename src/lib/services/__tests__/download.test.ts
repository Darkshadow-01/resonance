import { describe, it, expect, vi, beforeEach } from 'vitest';
import {
  downloadTrack,
  getDownloadedTracks,
  deleteDownload,
  clearCache,
  getStorageUsage,
  onDownloadProgress,
  wipeAllData,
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
