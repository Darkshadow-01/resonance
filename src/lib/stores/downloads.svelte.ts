import type { DownloadedTrack, DownloadProgress, StorageUsage } from '../services/download';

export interface DownloadsDependencies {
  downloadTrack(trackId: string): Promise<void>;
  getDownloadedTracks(): Promise<DownloadedTrack[]>;
  deleteDownload(trackId: string): Promise<void>;
  getStorageUsage(): Promise<StorageUsage>;
  clearCache(): Promise<void>;
  onDownloadProgress(callback: (progress: DownloadProgress) => void): Promise<() => void>;
}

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
  private deps: DownloadsDependencies;

  constructor(deps: DownloadsDependencies) {
    this.deps = deps;
  }

  get isDownloading(): boolean {
    return this.activeDownloads.length > 0;
  }

  async init(): Promise<void> {
    if (this.unlisten) return;
    await this.refreshDownloadedTracks();
    await this.refreshStorageUsage();
    try {
      const unlisten = await Promise.race([
        this.deps.onDownloadProgress((progress) => {
          this.updateProgress(progress);
        }),
        new Promise<() => void>((resolve) => setTimeout(() => resolve(() => {}), 3000)),
      ]);
      this.unlisten = unlisten;
    } catch {
      // Tauri API not available in browser context
    }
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
      await this.deps.downloadTrack(trackId);
      await this.refreshDownloadedTracks();
      await this.refreshStorageUsage();
    } catch (e) {
      console.error('Download failed:', e);
    } finally {
      this.activeDownloads = this.activeDownloads.filter((d) => d.trackId !== trackId);
    }
  }

  async deleteDownload(trackId: string): Promise<void> {
    await this.deps.deleteDownload(trackId);
    await this.refreshDownloadedTracks();
    await this.refreshStorageUsage();
  }

  async clearCache(): Promise<void> {
    await this.deps.clearCache();
    await this.refreshDownloadedTracks();
    await this.refreshStorageUsage();
  }

  async refreshDownloadedTracks(): Promise<void> {
    try {
      this.downloadedTracks = await this.deps.getDownloadedTracks();
    } catch (e) {
      console.error('Failed to load downloaded tracks:', e);
    }
  }

  async refreshStorageUsage(): Promise<void> {
    try {
      this.storageUsage = await this.deps.getStorageUsage();
    } catch (e) {
      console.error('Failed to load storage usage:', e);
    }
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

export function createDownloadStore(deps: DownloadsDependencies): DownloadStore {
  return new DownloadStore(deps);
}

import {
  downloadTrack as downloadTrackService,
  getDownloadedTracks as getDownloadedTracksService,
  deleteDownload as deleteDownloadService,
  getStorageUsage as getStorageUsageService,
  clearCache as clearCacheService,
  onDownloadProgress,
} from '../services/download';

const productionDownloadDependencies: DownloadsDependencies = {
  downloadTrack: downloadTrackService,
  getDownloadedTracks: getDownloadedTracksService,
  deleteDownload: deleteDownloadService,
  getStorageUsage: getStorageUsageService,
  clearCache: clearCacheService,
  onDownloadProgress,
};

export const downloads = createDownloadStore(productionDownloadDependencies);
