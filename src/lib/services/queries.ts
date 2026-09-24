import { invoke } from '@tauri-apps/api/core';
import type {
  ArtistRow,
  AlbumRow,
  TrackRow,
  PlaylistRow,
  SearchResults,
  QueueState,
} from './types';

export interface GenreCount {
  genre: string;
  album_count: number;
}

export interface YearCount {
  year: number;
  album_count: number;
}

export async function getAllArtists(limit?: number, offset?: number): Promise<ArtistRow[]> {
  return await invoke('get_all_artists', {
    limit: limit ?? null,
    offset: offset ?? null,
  });
}

export async function getArtist(artistId: string): Promise<ArtistRow | null> {
  return await invoke('get_artist', { artistId });
}

export async function getAllAlbums(limit?: number, offset?: number): Promise<AlbumRow[]> {
  return await invoke('get_all_albums', {
    limit: limit ?? null,
    offset: offset ?? null,
  });
}

/** Fisher-Yates sample of 12 albums, cached in sync_state until re-sync. */
export async function getDiscoverPicks(): Promise<AlbumRow[]> {
  return await invoke('get_discover_picks');
}

export async function getAlbumsByArtist(artistId: string): Promise<AlbumRow[]> {
  return await invoke('get_albums_by_artist', { artistId });
}

export async function getGenres(): Promise<GenreCount[]> {
  return await invoke('get_genres');
}

export async function getAlbumsByGenre(genre: string): Promise<AlbumRow[]> {
  return await invoke('get_albums_by_genre', { genre });
}

export async function getYears(): Promise<YearCount[]> {
  return await invoke('get_years');
}

export async function getAlbumsByYear(year: number): Promise<AlbumRow[]> {
  return await invoke('get_albums_by_year', { year });
}

export async function getTracksByAlbum(albumId: string): Promise<TrackRow[]> {
  return await invoke('get_tracks_by_album', { albumId });
}

export async function searchLocal(query: string): Promise<SearchResults> {
  return await invoke('search_local', { query });
}

export async function searchRemote(query: string): Promise<SearchResults> {
  return await invoke('search_remote', { query });
}

/** Local FTS5 first; empty → server search3 fallback (TRD). */
export async function searchLibrary(query: string): Promise<SearchResults> {
  const local = await searchLocal(query);
  if (local.artists.length > 0 || local.albums.length > 0 || local.tracks.length > 0) {
    return local;
  }
  try {
    return await searchRemote(query);
  } catch (e: unknown) {
    console.error('Remote search failed:', e instanceof Error ? e.message : String(e));
    return local;
  }
}

export async function getStarred(): Promise<SearchResults> {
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
