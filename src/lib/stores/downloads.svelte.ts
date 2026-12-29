import type { DownloadedTrack, DownloadProgress, StorageUsage } from '../services/download';
import type { TrackRow } from '../services/types';
import type { SortChoice, SortDirection } from '../services/sort';
import { DOWNLOAD_SORT_DEFAULT, DOWNLOAD_SORT_OPTIONS } from '../services/sort';
import { getSortChoice, setSortChoice } from '../services/sortPrefs';
import { sanitizeErrorMessage } from '$lib/utils/redact';
import {
  downloadTrack as downloadTrackService,
  getDownloadedTracks as getDownloadedTracksService,
  deleteDownload as deleteDownloadService,
  getStorageUsage as getStorageUsageService,
  clearCache as clearCacheService,
  downloadAlbumTracks as downloadAlbumTracksService,
  onDownloadProgress,
} from '../services/download';
import { getTracksByAlbum as getTracksByAlbumService } from '../services/queries';

export interface DownloadsDependencies {
  downloadTrack(trackId: string): Promise<void>;
  getDownloadedTracks(sort?: SortChoice): Promise<DownloadedTrack[]>;
  deleteDownload(trackId: string): Promise<void>;
  getStorageUsage(): Promise<StorageUsage>;
  clearCache(): Promise<void>;
  downloadAlbumTracks(albumId: string): Promise<string[]>;
  getTracksByAlbum(albumId: string): Promise<TrackRow[]>;
  onDownloadProgress(callback: (progress: DownloadProgress) => void): Promise<() => void>;
}

/**
 * Display metadata captured at enqueue time — progress events only carry a
 * track id, so the row's title/artist/artwork have to be known before the
 * download starts for the UI to show anything but the raw id.
 */
export interface DownloadMeta {
  title?: string;
  artist?: string;
  coverArt?: string | null;
}

/**
 * Human label for an active row. A missing/blank title degrades to a fixed
 * phrase — never to `trackId`, which is a server key, not a name.
 */
export function displayTitle(title?: string | null): string {
  const t = title?.trim();
  return t && t.length > 0 ? t : 'Untitled track';
}

export interface ActiveDownload extends DownloadMeta {
  trackId: string;
  bytesDownloaded: number;
  totalBytes: number;
  /**
   * Absent = downloading (also the shape of plain fixtures). `failed` rows
   * stay on screen until dismissed; successful rows are removed and reappear
   * in the downloaded list instead.
   */
  status?: 'downloading' | 'failed';
}

export class DownloadStore {
  activeDownloads: ActiveDownload[] = $state([]);
  downloadedTracks: DownloadedTrack[] = $state([]);
  storageUsage: StorageUsage | null = $state(null);
  /** SQL-backed list order (ticket 31), persisted per surface. */
  sortChoice: SortChoice = $state({ ...DOWNLOAD_SORT_DEFAULT });
  private unlisten: (() => void) | null = null;
  private progressStart: Promise<void> | null = null;
  /** Set by `destroy()`; a listener that resolves late must not be kept. */
  private destroyed = false;
  private deps: DownloadsDependencies;

  constructor(deps: DownloadsDependencies) {
    this.deps = deps;
    this.sortChoice = getSortChoice(
      'downloads',
      DOWNLOAD_SORT_DEFAULT,
      DOWNLOAD_SORT_OPTIONS.map((o) => o.value),
    );
  }

  /** True while at least one download is in flight (failed ones don't count). */
  get isDownloading(): boolean {
    return this.activeDownloads.some((d) => d.status !== 'failed');
  }

  /**
   * Attach the global `download-progress` listener (ticket 15: mounted from
   * the root layout, not the downloads page, so progress keeps flowing while
   * the user is elsewhere). Idempotent — safe to call from layout and page.
   */
  async startProgress(): Promise<void> {
    if (this.unlisten) return;
    if (this.progressStart) return this.progressStart;
    this.destroyed = false;
    this.progressStart = this.attachProgressListener();
    try {
      await this.progressStart;
    } finally {
      this.progressStart = null;
    }
  }

  private async attachProgressListener(): Promise<void> {
    if (this.unlisten) return;
    try {
      const unlisten = await Promise.race([
        this.deps.onDownloadProgress((progress) => {
          this.updateProgress(progress);
        }),
        new Promise<() => void>((resolve) => setTimeout(() => resolve(() => {}), 3000)),
      ]);
      // The 3 s timer can win while the real subscribe is still in flight.
      // If the store was destroyed in the meantime, drop the late listener
      // instead of parking it on a dead instance (it would never unlisten).
      if (this.destroyed) {
        unlisten();
        return;
      }
      // A second caller may have won the race while we awaited — keep one.
      if (!this.unlisten) this.unlisten = unlisten;
      else unlisten();
    } catch {
      // Tauri API not available in browser context
    }
  }

  /** Load the lists + attach the progress listener (downloads page mount). */
  async init(): Promise<void> {
    await this.refreshDownloadedTracks();
    await this.refreshStorageUsage();
    await this.startProgress();
  }

  /** Detach the progress listener (layout unmount / tests). */
  destroy(): void {
    this.destroyed = true;
    this.progressStart = null;
    if (this.unlisten) {
      this.unlisten();
      this.unlisten = null;
    }
  }

  async downloadTrack(trackId: string, meta?: DownloadMeta): Promise<void> {
    this.activeDownloads = [
      ...this.activeDownloads,
      {
        trackId,
        bytesDownloaded: 0,
        totalBytes: 0,
        ...meta,
        // Never fall back to the raw track id: progress events only carry the
        // id, so an unlabelled row would render a server key as its title.
        title: displayTitle(meta?.title),
      },
    ];

    try {
      await this.deps.downloadTrack(trackId);
      await this.refreshDownloadedTracks();
      await this.refreshStorageUsage();
      this.activeDownloads = this.activeDownloads.filter((d) => d.trackId !== trackId);
    } catch (e) {
      console.error('Download failed:', sanitizeErrorMessage(e));
      this.markFailed([trackId]);
    }
  }

  /**
   * Album download (ticket 15): register every track with its metadata up
   * front so the Active list shows real rows while progress events arrive,
   * then run the single backend command. Returns the ids the backend
   * actually enqueued (0 = everything was already downloaded).
   */
  async downloadAlbum(
    albumId: string,
    album: { title: string; artist?: string | null; coverArt?: string | null },
    tracks?: TrackRow[],
  ): Promise<string[]> {
    let known = tracks;
    if (!known) {
      try {
        known = await this.deps.getTracksByAlbum(albumId);
      } catch (e) {
        console.error('Failed to list album tracks:', sanitizeErrorMessage(e));
        known = [];
      }
    }
    const ids = known.map((t) => t.id);
    this.activeDownloads = [
      ...this.activeDownloads.filter((d) => !ids.includes(d.trackId)),
      ...known.map((t) => ({
        trackId: t.id,
        bytesDownloaded: 0,
        totalBytes: 0,
        title: displayTitle(t.title),
        artist: t.artist ?? album.artist ?? undefined,
        coverArt: t.cover_art ?? album.coverArt ?? null,
      })),
    ];

    try {
      const enqueued = await this.deps.downloadAlbumTracks(albumId);
      this.activeDownloads = this.activeDownloads.filter((d) => !ids.includes(d.trackId));
      await this.refreshDownloadedTracks();
      await this.refreshStorageUsage();
      return enqueued;
    } catch (e) {
      this.markFailed(ids);
      throw e;
    }
  }

  /** Drop a failed row from the Active list (its error is already logged). */
  dismissActive(trackId: string): void {
    this.activeDownloads = this.activeDownloads.filter((d) => d.trackId !== trackId);
  }

  private markFailed(trackIds: string[]): void {
    this.activeDownloads = this.activeDownloads.map((d) =>
      trackIds.includes(d.trackId) ? { ...d, status: 'failed' as const } : d,
    );
  }

  /** Reorder the downloaded list server-side (ticket 31) and refetch. */
  async setSort(key: string, dir: SortDirection): Promise<void> {
    this.sortChoice = { key, dir };
    setSortChoice('downloads', this.sortChoice);
    await this.refreshDownloadedTracks();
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
      this.downloadedTracks = await this.deps.getDownloadedTracks(this.sortChoice);
    } catch (e) {
      console.error('Failed to load downloaded tracks:', sanitizeErrorMessage(e));
    }
  }

  async refreshStorageUsage(): Promise<void> {
    try {
      this.storageUsage = await this.deps.getStorageUsage();
    } catch (e) {
      console.error('Failed to load storage usage:', sanitizeErrorMessage(e));
    }
  }

  isDownloaded(trackId: string): boolean {
    return this.downloadedTracks.some((t) => t.track_id === trackId);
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

export const downloads = new DownloadStore({
  downloadTrack: downloadTrackService,
  getDownloadedTracks: getDownloadedTracksService,
  deleteDownload: deleteDownloadService,
  getStorageUsage: getStorageUsageService,
  clearCache: clearCacheService,
  downloadAlbumTracks: downloadAlbumTracksService,
  getTracksByAlbum: getTracksByAlbumService,
  onDownloadProgress,
});
