import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { SortChoice } from './sort';

export interface DownloadedTrack {
  track_id: string;
  title: string;
  artist: string;
  album: string;
  file_path: string;
  file_size: number;
  downloaded_at: string;
}

export interface StorageUsage {
  cache_size_bytes: number;
  track_count: number;
}

export interface DownloadProgress {
  track_id: string;
  bytes_downloaded: number;
  total_bytes: number;
}

export async function downloadTrack(trackId: string): Promise<void> {
  await invoke('download_track', { trackId });
}

/** Sorted in SQL (ticket 31): `sort_by`/`sort_dir` are allowlisted server-side. */
export async function getDownloadedTracks(sort?: SortChoice): Promise<DownloadedTrack[]> {
  return await invoke<DownloadedTrack[]>('get_downloaded_tracks', {
    sortBy: sort?.key ?? null,
    sortDir: sort?.dir ?? null,
  });
}

export async function deleteDownload(trackId: string): Promise<void> {
  await invoke('delete_download', { trackId });
}

export async function clearCache(): Promise<void> {
  await invoke('clear_cache');
}

export async function getStorageUsage(): Promise<StorageUsage> {
  return await invoke<StorageUsage>('get_storage_usage');
}

export function onDownloadProgress(
  callback: (progress: DownloadProgress) => void,
): Promise<() => void> {
  return listen<DownloadProgress>('download-progress', (event) => {
    callback(event.payload);
  });
}

export async function downloadAlbumTracks(albumId: string): Promise<string[]> {
  return await invoke<string[]>('download_album_tracks', { albumId });
}

// --- Ticket 15: persisted download settings (Settings → Storage) ----------

/** Configured cache cap in bytes (backend default 10 GB). */
export async function getMaxCacheSize(): Promise<number> {
  return await invoke<number>('get_max_cache_size');
}

/** Persist the cache cap in bytes (> 0); the backend evicts down to it. */
export async function setMaxCacheSize(maxSizeBytes: number): Promise<void> {
  await invoke('set_max_cache_size', { maxSizeBytes });
}

/** Configured download TTL in days (backend default 30). */
export async function getDownloadTtl(): Promise<number> {
  return await invoke<number>('get_download_ttl');
}

/** Persist the TTL in days (1..=3650) and sweep expired downloads now. */
export async function setDownloadTtl(ttlDays: number): Promise<void> {
  await invoke('set_download_ttl', { ttlDays });
}

/** Manual TTL sweep — returns how many downloads were removed. */
export async function cleanupDownloads(): Promise<number> {
  return await invoke<number>('cleanup_downloads');
}

/**
 * Where new downloads are written, the app's default, and whether the user has
 * overridden it. The default is an application *cache* directory, which an OS
 * or cleaner may remove — that is what the override exists for.
 */
export interface DownloadsDirInfo {
  path: string;
  default_path: string;
  is_default: boolean;
}

export async function getDownloadsDir(): Promise<DownloadsDirInfo> {
  return await invoke<DownloadsDirInfo>('get_downloads_dir');
}

/** Adopt an absolute directory for new downloads (created if absent). */
export async function setDownloadsDir(path: string): Promise<DownloadsDirInfo> {
  return await invoke<DownloadsDirInfo>('set_downloads_dir', { path });
}

/** Drop the override and return to the default directory. */
export async function resetDownloadsDir(): Promise<DownloadsDirInfo> {
  return await invoke<DownloadsDirInfo>('reset_downloads_dir');
}

/** Wipe all local library/queue/cache data on the Rust side. */
export async function wipeAllData(): Promise<void> {
  await invoke('wipe_all_data');
}
