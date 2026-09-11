import { invoke } from '@tauri-apps/api/core';
import type {
  ArtistRow,
  AlbumRow,
  TrackRow,
  PlaylistRow,
  SearchResults,
  StarredResults,
  QueueState,
} from './types';

export async function getAllArtists(): Promise<ArtistRow[]> {
  return await invoke('get_all_artists');
}

export async function getArtist(artistId: string): Promise<ArtistRow | null> {
  return await invoke('get_artist', { artistId });
}

export async function getAllAlbums(): Promise<AlbumRow[]> {
  return await invoke('get_all_albums');
}

export async function getAlbumsByArtist(artistId: string): Promise<AlbumRow[]> {
  return await invoke('get_albums_by_artist', { artistId });
}

export async function getTracksByAlbum(albumId: string): Promise<TrackRow[]> {
  return await invoke('get_tracks_by_album', { albumId });
}

export async function searchLocal(query: string): Promise<SearchResults> {
  return await invoke('search_local', { query });
}

export async function getStarred(): Promise<StarredResults> {
  return await invoke('get_starred');
}

export async function getPlaylists(): Promise<PlaylistRow[]> {
  return await invoke('get_playlists');
}

export async function getPlaylistTracks(playlistId: string): Promise<TrackRow[]> {
  return await invoke('get_playlist_tracks', { playlistId });
}

export async function saveQueueState(
  tracks: {
    id: string;
    url: string;
    title: string;
    artist: string;
    duration: number;
    cover_art: string | null;
    starred: string | null;
  }[],
  index: number,
  shuffle: boolean,
  repeatMode: string,
): Promise<void> {
  await invoke('save_queue_state', {
    trackJson: JSON.stringify(tracks),
    queueIndex: index,
    shuffle,
    repeatMode,
  });
}

export async function loadQueueState(): Promise<QueueState | null> {
  return await invoke<QueueState | null>('load_queue_state');
}

export async function loadQueueTrackJson(): Promise<string | null> {
  return await invoke<string | null>('load_queue_track_json');
}

export async function pruneStaleQueueState(trackJson: string): Promise<string> {
  return await invoke<string>('prune_stale_queue_state', { trackJson });
}
