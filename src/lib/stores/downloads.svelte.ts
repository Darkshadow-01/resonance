import {
  downloadTrack as downloadTrackService,
  cancelDownload as cancelDownloadService,
  isTrackDownloaded as isTrackDownloadedService,
  getDownloadedTracks as getDownloadedTracksService,
  deleteDownload as deleteDownloadService,
  getStorageUsage as getStorageUsageService,
  clearCache as clearCacheService,
  onDownloadProgress,
  type DownloadedTrack,
  type DownloadProgress,
  type StorageUsage,
} from '../services/download';

export interface ActiveDownload {
  trackId: string;
  bytesDownloaded: number;
  totalBytes: number;
}

export class DownloadStore {
  activeDownloads: ActiveDownload[] = $state([]);
  downloadedTracks: DownloadedTrack[] = $state([]);
  storageUsage: StorageUsage | null = $state(null);
  private unlisten: (() => void) | null = null;

  get isDownloading(): boolean {
    return this.activeDownloads.length > 0;
  }

  async init(): Promise<void> {
    await this.refreshDownloadedTracks();
    await this.refreshStorageUsage();

    this.unlisten = await onDownloadProgress((progress) => {
      this.updateProgress(progress);
    });
  }

  destroy(): void {
    if (this.unlisten) {
      this.unlisten();
      this.unlisten = null;
    }
  }

  async downloadTrack(trackId: string): Promise<void> {
    this.activeDownloads = [
      ...this.activeDownloads,
      { trackId, bytesDownloaded: 0, totalBytes: 0 },
    ];

    try {
      await downloadTrackService(trackId);
      await this.refreshDownloadedTracks();
      await this.refreshStorageUsage();
    } catch (e) {
      console.error('Download failed:', e);
    } finally {
      this.activeDownloads = this.activeDownloads.filter((d) => d.trackId !== trackId);
    }
  }

  async cancelDownload(trackId: string): Promise<void> {
    await cancelDownloadService(trackId);
    this.activeDownloads = this.activeDownloads.filter((d) => d.trackId !== trackId);
  }

  async isTrackDownloaded(trackId: string): Promise<boolean> {
    return await isTrackDownloadedService(trackId);
  }

  async refreshDownloadedTracks(): Promise<void> {
    try {
      this.downloadedTracks = await getDownloadedTracksService();
    } catch (e) {
      console.error('Failed to load downloaded tracks:', e);
    }
  }

  async refreshStorageUsage(): Promise<void> {
    try {
      this.storageUsage = await getStorageUsageService();
    } catch (e) {
      console.error('Failed to load storage usage:', e);
    }
  }

  async deleteDownload(trackId: string): Promise<void> {
    await deleteDownloadService(trackId);
    await this.refreshDownloadedTracks();
    await this.refreshStorageUsage();
  }

  async clearCache(): Promise<void> {
    await clearCacheService();
    await this.refreshDownloadedTracks();
    await this.refreshStorageUsage();
  }

  isTrackActive(trackId: string): boolean {
    return this.activeDownloads.some((d) => d.trackId === trackId);
  }

  getTrackProgress(trackId: string): ActiveDownload | undefined {
    return this.activeDownloads.find((d) => d.trackId === trackId);
  }

  getFilePath(trackId: string): string | null {
    const track = this.downloadedTracks.find((t) => t.track_id === trackId);
    return track?.file_path ?? null;
  }

  private updateProgress(progress: DownloadProgress): void {
    this.activeDownloads = this.activeDownloads.map((d) => {
      if (d.trackId === progress.track_id) {
        return {
          ...d,
          bytesDownloaded: progress.bytes_downloaded,
          totalBytes: progress.total_bytes,
        };
      }
      return d;
    });
  }
}

export const downloads = new DownloadStore();
