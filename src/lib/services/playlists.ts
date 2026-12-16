import { invoke } from '@tauri-apps/api/core';
import { runPlaylistMutation } from './playlist-op-queue';

/**
 * Playlist writes go through the offline mutation queue: they return
 * `true` when the server confirmed the change, `false` when it was queued
 * for retry (offline). Callers must not show a success message on `false`.
 */

export async function createPlaylist(name: string): Promise<boolean> {
  return runPlaylistMutation({ kind: 'create', playlistId: '', name });
}

export async function renamePlaylist(playlistId: string, name: string): Promise<boolean> {
  return runPlaylistMutation({ kind: 'rename', playlistId, name });
}

export async function deletePlaylist(playlistId: string): Promise<boolean> {
  return runPlaylistMutation({ kind: 'delete', playlistId });
}

export async function addTrackToPlaylist(playlistId: string, trackId: string): Promise<boolean> {
  return runPlaylistMutation({ kind: 'add-track', playlistId, trackId });
}

/** Remove by 0-based playlist position (Subsonic songIndexToRemove). */
export async function removeTrackFromPlaylist(playlistId: string, index: number): Promise<boolean> {
  return runPlaylistMutation({ kind: 'remove-track', playlistId, index });
}

/** Reorder playlist tracks (server clear+append; local positions rewritten). */
export async function reorderPlaylist(playlistId: string, trackIds: string[]): Promise<boolean> {
  return runPlaylistMutation({ kind: 'reorder', playlistId, trackIds });
}

/** Best-effort; empty array if server lacks OpenSubsonic. */
export async function getOpenSubsonicExtensions(): Promise<string[]> {
  return await invoke<string[]>('get_open_subsonic_extensions');
}
