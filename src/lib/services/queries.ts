import { invoke } from '@tauri-apps/api/core';
import type {
  ArtistRow,
  AlbumRow,
  TrackRow,
  PlaylistRow,
  SearchResults,
  QueueState,
  PersistedQueue,
  ServerQueue,
  AdoptedQueue,
  PlayedTrackRow,
  LocalDiscoveryData,
  SmartFilterQuery,
  BrowseFacetsParams,
} from './types';
import type { SortChoice } from './sort';
import { sanitizeErrorMessage } from '$lib/utils/redact';
import { connectivity } from '$lib/stores/connectivity.svelte';
import { recordSearchLocal } from './metrics';

export interface GenreCount {
  genre: string;
  album_count: number;
}

export interface YearCount {
  year: number;
  album_count: number;
}

/**
 * Ticket 31 — `sort_by`/`sort_dir` ride the list commands as camelCase args.
 * Rust allowlists both against a fixed key table (`queries/sort.rs`) before
 * any SQL is built; an unknown key rejects the command rather than interpolating.
 * Omitted (`null`) → the query's own default ORDER BY.
 */
export async function getAllArtists(
  limit?: number,
  offset?: number,
  sort?: SortChoice,
): Promise<ArtistRow[]> {
  return await invoke('get_all_artists', {
    limit: limit ?? null,
    offset: offset ?? null,
    sortBy: sort?.key ?? null,
    sortDir: sort?.dir ?? null,
  });
}

export async function getArtist(artistId: string): Promise<ArtistRow | null> {
  return await invoke('get_artist', { artistId });
}

export interface ArtistInfo {
  bio: string | null;
  image_url: string | null;
}

/** Server `getArtistInfo2` bio/image; empty fields when unsupported/offline. */
export async function getArtistInfo(artistId: string): Promise<ArtistInfo> {
  return await invoke('get_artist_info', { artistId });
}

export async function getAlbumById(albumId: string): Promise<AlbumRow | null> {
  return await invoke('get_album_by_id', { albumId });
}

export interface AlbumFallback {
  album: AlbumRow;
  tracks: TrackRow[];
}

/** Server `getAlbum` when album is not in local DB (pre-sync search results). */
export async function getAlbumFallback(albumId: string): Promise<AlbumFallback> {
  return await invoke('get_album_fallback', { albumId });
}

export async function getAllAlbums(
  limit?: number,
  offset?: number,
  sort?: SortChoice,
): Promise<AlbumRow[]> {
  return await invoke('get_all_albums', {
    limit: limit ?? null,
    offset: offset ?? null,
    sortBy: sort?.key ?? null,
    sortDir: sort?.dir ?? null,
  });
}

/** Fisher-Yates sample of 12 albums, cached in sync_state until re-sync. */
export async function getDiscoverPicks(): Promise<AlbumRow[]> {
  return await invoke('get_discover_picks');
}

/** Server `getAlbumList2` shelf (e.g. `recent`, `frequent`). Not persisted locally. */
export async function getAlbumListRemote(
  listType: 'recent' | 'frequent' | 'random' | 'starred' | 'newest',
  size: number,
): Promise<AlbumRow[]> {
  return await invoke('get_album_list_remote', { listType, size });
}

export async function getAlbumsByArtist(artistId: string, sort?: SortChoice): Promise<AlbumRow[]> {
  return await invoke('get_albums_by_artist', {
    artistId,
    sortBy: sort?.key ?? null,
    sortDir: sort?.dir ?? null,
  });
}

export async function getGenres(): Promise<GenreCount[]> {
  return await invoke('get_genres');
}

/**
 * One bounded page of albums plus a next-page signal.
 * Mirrors `AlbumPage` in `src-tauri/src/queries/albums.rs` — change both.
 */
export interface AlbumPage {
  albums: AlbumRow[];
  /** True when more rows exist beyond this page (exact, not inferred). */
  has_more: boolean;
}

/**
 * Albums of one genre, newest first. `limit`/`offset` are optional: the
 * backend defaults to its own page size and clamps any value it is given, so
 * an omitted pair can never mean "unbounded".
 */
export async function getAlbumsByGenre(
  genre: string,
  limit?: number,
  offset?: number,
): Promise<AlbumPage> {
  return await invoke('get_albums_by_genre', {
    genre,
    limit: limit ?? null,
    offset: offset ?? null,
  });
}

export async function getYears(): Promise<YearCount[]> {
  return await invoke('get_years');
}

/** Albums from one year — same bounded-page contract as [`getAlbumsByGenre`]. */
export async function getAlbumsByYear(
  year: number,
  limit?: number,
  offset?: number,
): Promise<AlbumPage> {
  return await invoke('get_albums_by_year', {
    year,
    limit: limit ?? null,
    offset: offset ?? null,
  });
}

export async function getTracksByAlbum(albumId: string): Promise<TrackRow[]> {
  return await invoke('get_tracks_by_album', { albumId });
}

/**
 * Ticket 38 — one track from the server (`getSong`), falling back to the
 * synced local row when the network fails, for the `/track/[id]` deep link.
 * Unknown ids still reject and the caller renders "not found".
 */
export async function getSong(songId: string): Promise<TrackRow> {
  return await invoke<TrackRow>('get_song', { songId });
}

/**
 * Ticket 17 — local play history, newest first (`get_recently_played`).
 * Reads the local SQLite table only: works offline, reflects plays recorded
 * on this device, never blocks on the server.
 */
export async function getRecentlyPlayed(limit?: number): Promise<PlayedTrackRow[]> {
  return await invoke('get_recently_played', { limit: limit ?? null });
}

/** Which sections a paged `search_local` call populates. */
export type SearchSection = 'all' | 'artists' | 'albums' | 'tracks';

export interface SearchLocalOptions {
  /**
   * Omit for the initial load — all three sections come back populated.
   * A scoped call returns ONLY that section's rows (the others are empty,
   * `has_more: false`), so the caller merges instead of replacing.
   */
  section?: SearchSection;
  /** Page size. Backend defaults to 30 and clamps to `[1, 100]`. */
  limit?: number;
  /** Rows to skip within the section. Backend defaults to 0. */
  offset?: number;
}

export async function searchLocal(
  query: string,
  opts: SearchLocalOptions = {},
): Promise<SearchResults> {
  // Ticket 40 — search-local latency sample (bounded ring in `metrics.ts`).
  // Timed in a `finally` so a rejected search still records its duration.
  const startedAt = performance.now();
  try {
    return await invoke('search_local', { query, ...opts });
  } finally {
    recordSearchLocal(performance.now() - startedAt);
  }
}

export async function searchRemote(query: string): Promise<SearchResults> {
  return await invoke('search_remote', { query });
}

export async function searchPlaylistsLocal(query: string, limit?: number): Promise<PlaylistRow[]> {
  return await invoke<PlaylistRow[]>('search_playlists_local', {
    query,
    limit: limit ?? null,
  });
}

export interface LibrarySearch {
  results: SearchResults;
  /** Where results came from: local FTS5 or server search3. */
  source: 'local' | 'server';
  /** True when local was empty and server search also failed (offline/unreachable). */
  remoteFailed: boolean;
}

/** Local FTS5 first; empty → server search3 fallback (TRD). Provenance returned for UI badge. */
export async function searchLibrary(query: string): Promise<LibrarySearch> {
  const local = await searchLocal(query);
  if (
    !connectivity.online ||
    local.artists.length > 0 ||
    local.albums.length > 0 ||
    local.tracks.length > 0
  ) {
    return { results: local, source: 'local', remoteFailed: false };
  }
  try {
    const remote = await searchRemote(query);
    return { results: remote, source: 'server', remoteFailed: false };
  } catch (e: unknown) {
    console.error('Remote search failed:', sanitizeErrorMessage(e));
    return { results: local, source: 'local', remoteFailed: true };
  }
}

/**
 * Per-section sorts for `get_starred` (ticket 31): the three lists carry
 * independently persisted prefs, so each gets its own `(key, dir)` pair —
 * matching `StarredSorts` in `queries/mod.rs`.
 */
export interface StarredSort {
  artists?: SortChoice;
  albums?: SortChoice;
  tracks?: SortChoice;
}

export async function getStarred(sort?: StarredSort): Promise<SearchResults> {
  return await invoke('get_starred', {
    artistSortBy: sort?.artists?.key ?? null,
    artistSortDir: sort?.artists?.dir ?? null,
    albumSortBy: sort?.albums?.key ?? null,
    albumSortDir: sort?.albums?.dir ?? null,
    trackSortBy: sort?.tracks?.key ?? null,
    trackSortDir: sort?.tracks?.dir ?? null,
  });
}

export async function getPlaylists(sort?: SortChoice): Promise<PlaylistRow[]> {
  return await invoke('get_playlists', {
    sortBy: sort?.key ?? null,
    sortDir: sort?.dir ?? null,
  });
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

/** The queue saved from any client (Subsonic `getPlayQueue`), if any. */
export async function loadServerPlayQueue(): Promise<
  (QueueState & { position_ms: number }) | null
> {
  return await invoke<(QueueState & { position_ms: number }) | null>('get_server_play_queue');
}

/** Publish this device's queue for the other clients (Subsonic `savePlayQueue`). */
export async function saveServerPlayQueue(
  songIds: string[],
  current: string,
  positionMs: number,
): Promise<void> {
  await invoke('save_server_play_queue', { songIds, current, positionMs });
}

/**
 * Decide which saved queue to restore: the server's session when it has
 * tracks, otherwise this device's row. The rule is the core's; this only
 * carries both states over.
 */
export async function adoptQueueState(
  local: PersistedQueue | null,
  server: ServerQueue | null,
): Promise<AdoptedQueue | null> {
  return await invoke<AdoptedQueue | null>('queue_adopt', { local, server });
}

/** Full-library SQL-backed discovery (mixes, forgotten albums, decades, top genres). */
export async function getLocalDiscovery(): Promise<LocalDiscoveryData> {
  return await invoke<LocalDiscoveryData>('get_local_discovery');
}

/** Evaluates a smart filter rule in SQLite across 100% of synced tracks. */
export async function querySmartFilterTracks(filter: SmartFilterQuery): Promise<TrackRow[]> {
  return await invoke<TrackRow[]>('query_smart_filter_tracks', { filter });
}

/** Distinct album/track decades present in the local library, newest first. */
export async function getLibraryDecades(): Promise<number[]> {
  return await invoke<number[]>('get_library_decades');
}

/** Library-wide faceted search & empty-query browse with exact pagination. */
export async function browseLibraryFacets(params: BrowseFacetsParams): Promise<SearchResults> {
  return await invoke<SearchResults>('browse_library_facets', {
    params: {
      query: params.query ?? null,
      section: params.section ?? null,
      genre: params.genre ?? null,
      decade: params.decade ?? null,
      losslessOnly: Boolean(params.losslessOnly),
      downloadedOnly: Boolean(params.downloadedOnly),
      limit: params.limit ?? null,
      offset: params.offset ?? null,
    },
  });
}
