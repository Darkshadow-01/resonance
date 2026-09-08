import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

export interface DownloadStatusInfo {
  track_id: string;
  status: string;
  file_path: string | null;
  file_size: number;
}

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

export interface LruTrack {
  track_id: string;
  file_path: string;
  file_size: number;
}

export async function downloadTrack(trackId: string): Promise<void> {
  await invoke('download_track', { trackId });
}

export async function cancelDownload(trackId: string): Promise<void> {
  await invoke('cancel_download', { trackId });
}

export async function getDownloadStatus(): Promise<DownloadStatusInfo[]> {
  return await invoke<DownloadStatusInfo[]>('get_download_status');
}

export async function isTrackDownloaded(trackId: string): Promise<boolean> {
  return await invoke<boolean>('is_track_downloaded', { trackId });
}

export async function getDownloadedTracks(): Promise<DownloadedTrack[]> {
  return await invoke<DownloadedTrack[]>('get_downloaded_tracks');
}

export async function deleteDownload(trackId: string): Promise<void> {
  await invoke('delete_download', { trackId });
}

export async function getCacheSize(): Promise<number> {
  return await invoke<number>('get_cache_size');
}

export async function clearCache(): Promise<void> {
  await invoke('clear_cache');
}

export async function getStorageUsage(): Promise<StorageUsage> {
  return await invoke<StorageUsage>('get_storage_usage');
}

export async function getLruTracks(count: number): Promise<LruTrack[]> {
  return await invoke<LruTrack[]>('get_lru_tracks', { count });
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
