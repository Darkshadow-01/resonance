import { invoke } from '@tauri-apps/api/core';

export async function createPlaylist(name: string): Promise<string> {
  return await invoke<string>('create_playlist', { name });
}

export async function renamePlaylist(playlistId: string, name: string): Promise<void> {
  await invoke('rename_playlist', { playlistId, name });
}

export async function deletePlaylist(playlistId: string): Promise<void> {
  await invoke('delete_playlist', { playlistId });
}

export async function addTrackToPlaylist(playlistId: string, trackId: string): Promise<void> {
  await invoke('add_track_to_playlist', { playlistId, trackId });
}

/** Remove by 0-based playlist position (Subsonic songIndexToRemove). */
export async function removeTrackFromPlaylist(playlistId: string, index: number): Promise<void> {
  await invoke('remove_track_from_playlist', { playlistId, index });
}

/** Best-effort; empty array if server lacks OpenSubsonic. */
export async function getOpenSubsonicExtensions(): Promise<string[]> {
  return await invoke<string[]>('get_open_subsonic_extensions');
}
