import { invoke } from '@tauri-apps/api/core';
import type {
  ArtistRow,
  AlbumRow,
  TrackRow,
  PlaylistRow,
  SearchResults,
  StarredResults,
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
