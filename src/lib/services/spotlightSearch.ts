import {
  browseLibraryFacets,
  searchLocal,
  searchPlaylistsLocal,
  searchRemote,
} from '$lib/services/queries';
import type {
  AlbumRow,
  ArtistRow,
  PlaylistRow,
  SearchResults,
  TrackRow,
} from '$lib/services/types';
import {
  asAlbumId,
  asArtistId,
  asPlaylistId,
  asTrackId,
  type AlbumId,
  type ArtistId,
  type PlaylistId,
  type TrackId,
} from '$lib/types/brand';
import { assertNever } from '$lib/types/exhaustive';
import { rankCommands } from '$lib/components/CommandPalette/fuzzy';
import type { Command } from '$lib/components/CommandPalette/commands';

export type SpotlightScope =
  'all' | 'tracks' | 'albums' | 'artists' | 'playlists' | 'lossless' | 'downloaded' | 'commands';

export const SPOTLIGHT_SCOPES = [
  { id: 'all', label: 'All' },
  { id: 'tracks', label: 'Tracks' },
  { id: 'albums', label: 'Albums' },
  { id: 'artists', label: 'Artists' },
  { id: 'playlists', label: 'Playlists' },
  { id: 'lossless', label: 'Lossless' },
  { id: 'downloaded', label: 'Downloaded' },
  { id: 'commands', label: 'Commands' },
] as const satisfies ReadonlyArray<{ id: SpotlightScope; label: string }>;

export type SpotlightItem =
  | {
      kind: 'top-match';
      target:
        | { entity: 'track'; trackId: TrackId; track: TrackRow }
        | { entity: 'album'; albumId: AlbumId; album: AlbumRow }
        | { entity: 'artist'; artistId: ArtistId; artist: ArtistRow }
        | { entity: 'playlist'; playlistId: PlaylistId; playlist: PlaylistRow };
    }
  | { kind: 'track'; trackId: TrackId; track: TrackRow }
  | { kind: 'album'; albumId: AlbumId; album: AlbumRow }
  | { kind: 'artist'; artistId: ArtistId; artist: ArtistRow }
  | { kind: 'playlist'; playlistId: PlaylistId; playlist: PlaylistRow }
  | { kind: 'command'; command: Command };

export interface SpotlightSearchResult {
  items: SpotlightItem[];
  source: 'local' | 'server' | 'commands-only';
  remoteFailed: boolean;
}

const RECENT_SPOTLIGHT_KEY = 'resonance.spotlight_recent';
const MAX_RECENT_QUERIES = 5;

function getStorage(): Storage | null {
  try {
    return typeof localStorage !== 'undefined' ? localStorage : null;
  } catch {
    return null;
  }
}

export function getRecentSpotlightQueries(): string[] {
  const storage = getStorage();
  if (!storage) return [];
  try {
    const raw = storage.getItem(RECENT_SPOTLIGHT_KEY);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter((entry): entry is string => typeof entry === 'string' && entry.trim().length > 0)
      .slice(0, MAX_RECENT_QUERIES);
  } catch {
    return [];
  }
}

export function saveRecentSpotlightQuery(query: string): string[] {
  const trimmed = query.trim();
  if (!trimmed) return getRecentSpotlightQueries();
  const next = [
    trimmed,
    ...getRecentSpotlightQueries().filter((q) => q.toLowerCase() !== trimmed.toLowerCase()),
  ].slice(0, MAX_RECENT_QUERIES);
  const storage = getStorage();
  if (storage) {
    try {
      storage.setItem(RECENT_SPOTLIGHT_KEY, JSON.stringify(next));
    } catch {
      // Ignore quota / private mode failures.
    }
  }
  return next;
}

export function clearRecentSpotlightQueries(): void {
  const storage = getStorage();
  if (!storage) return;
  try {
    storage.removeItem(RECENT_SPOTLIGHT_KEY);
  } catch {
    // Ignore storage failures.
  }
}

export function getSpotlightItemId(item: SpotlightItem): string {
  switch (item.kind) {
    case 'command':
      return `cp-opt-${item.command.id}`;
    case 'track':
      return `cp-opt-track-${item.trackId}`;
    case 'album':
      return `cp-opt-album-${item.albumId}`;
    case 'artist':
      return `cp-opt-artist-${item.artistId}`;
    case 'playlist':
      return `cp-opt-playlist-${item.playlistId}`;
    case 'top-match': {
      switch (item.target.entity) {
        case 'track':
          return `cp-opt-top-track-${item.target.trackId}`;
        case 'album':
          return `cp-opt-top-album-${item.target.albumId}`;
        case 'artist':
          return `cp-opt-top-artist-${item.target.artistId}`;
        case 'playlist':
          return `cp-opt-top-playlist-${item.target.playlistId}`;
        default:
          return assertNever(item.target);
      }
    }
    default:
      return assertNever(item);
  }
}

export function getSpotlightGroupLabel(item: SpotlightItem): string {
  switch (item.kind) {
    case 'top-match':
      return 'Top Match';
    case 'track':
      return 'Tracks';
    case 'album':
      return 'Albums';
    case 'artist':
      return 'Artists';
    case 'playlist':
      return 'Playlists';
    case 'command':
      return item.command.category;
    default:
      return assertNever(item);
  }
}

function normalizeScoreText(value: string): string {
  return value.trim().toLowerCase();
}

function matchScore(candidate: string, query: string): number {
  const text = normalizeScoreText(candidate);
  const q = normalizeScoreText(query);
  if (!q || !text) return 0;
  if (text === q) return 100;
  if (text.startsWith(q)) return 80;
  if (text.includes(q)) return 60;
  return 20;
}

function pickTopMatch(
  query: string,
  tracks: readonly TrackRow[],
  albums: readonly AlbumRow[],
  artists: readonly ArtistRow[],
  playlists: readonly PlaylistRow[],
): Extract<SpotlightItem, { kind: 'top-match' }> | null {
  let bestScore = -1;
  let bestItem: Extract<SpotlightItem, { kind: 'top-match' }> | null = null;

  const firstArtist = artists[0];
  if (firstArtist) {
    const score = matchScore(firstArtist.name, query) + 4;
    if (score > bestScore) {
      bestScore = score;
      bestItem = {
        kind: 'top-match',
        target: { entity: 'artist', artistId: asArtistId(firstArtist.id), artist: firstArtist },
      };
    }
  }

  const firstAlbum = albums[0];
  if (firstAlbum) {
    const score = matchScore(firstAlbum.name, query) + 3;
    if (score > bestScore) {
      bestScore = score;
      bestItem = {
        kind: 'top-match',
        target: { entity: 'album', albumId: asAlbumId(firstAlbum.id), album: firstAlbum },
      };
    }
  }

  const firstTrack = tracks[0];
  if (firstTrack) {
    const score = matchScore(firstTrack.title, query) + 2;
    if (score > bestScore) {
      bestScore = score;
      bestItem = {
        kind: 'top-match',
        target: { entity: 'track', trackId: asTrackId(firstTrack.id), track: firstTrack },
      };
    }
  }

  const firstPlaylist = playlists[0];
  if (firstPlaylist) {
    const score = matchScore(firstPlaylist.name, query) + 1;
    if (score > bestScore) {
      bestItem = {
        kind: 'top-match',
        target: {
          entity: 'playlist',
          playlistId: asPlaylistId(firstPlaylist.id),
          playlist: firstPlaylist,
        },
      };
    }
  }

  return bestItem;
}

function emptySearchResults(): SearchResults {
  return { artists: [], albums: [], tracks: [] };
}

async function safeSearchLocal(query: string, limit: number): Promise<SearchResults> {
  try {
    const res = await searchLocal(query, { limit });
    return res ?? emptySearchResults();
  } catch {
    return emptySearchResults();
  }
}

async function safeSearchPlaylists(query: string, limit: number): Promise<PlaylistRow[]> {
  try {
    const res = await searchPlaylistsLocal(query, limit);
    return Array.isArray(res) ? res : [];
  } catch {
    return [];
  }
}

async function safeBrowseFacets(
  query: string,
  opts: { losslessOnly?: boolean; downloadedOnly?: boolean },
  limit: number,
): Promise<SearchResults> {
  try {
    const res = await browseLibraryFacets({
      query: query.trim() ? query.trim() : null,
      section: 'tracks',
      losslessOnly: Boolean(opts.losslessOnly),
      downloadedOnly: Boolean(opts.downloadedOnly),
      limit,
      offset: 0,
    });
    return res ?? emptySearchResults();
  } catch {
    return emptySearchResults();
  }
}

function isTopMatchDuplicate(
  topMatch: Extract<SpotlightItem, { kind: 'top-match' }> | null,
  kind: 'track' | 'album' | 'artist' | 'playlist',
  id: string,
): boolean {
  if (!topMatch) return false;
  switch (topMatch.target.entity) {
    case 'track':
      return kind === 'track' && topMatch.target.track.id === id;
    case 'album':
      return kind === 'album' && topMatch.target.album.id === id;
    case 'artist':
      return kind === 'artist' && topMatch.target.artist.id === id;
    case 'playlist':
      return kind === 'playlist' && topMatch.target.playlist.id === id;
    default:
      return assertNever(topMatch.target);
  }
}

/**
 * Execute unified 100% self-hosted Spotlight search across Navidrome/local
 * library entities (Tracks, Albums, Artists, Playlists) and app commands.
 *
 * - Empty query in `'all'` or `'commands'` returns `COMMANDS` immediately (no
 *   IPC round-trip) so Cmd/Ctrl+K stays instantaneous as a command launcher.
 * - Empty query in `'lossless'` / `'downloaded'` browses synced facets directly.
 * - Non-empty queries combine local SQLite FTS5, playlist filtering, and (when
 *   all local music buckets are empty on `'all'`) an optional `searchRemote`
 *   server fallback.
 */
export async function searchSpotlight(
  rawQuery: string,
  scope: SpotlightScope,
  commands: readonly Command[],
): Promise<SpotlightSearchResult> {
  const query = rawQuery.trim();
  const rankedCommands: SpotlightItem[] = rankCommands(rawQuery, [...commands]).map((entry) => ({
    kind: 'command',
    command: entry.command,
  }));

  if (scope === 'commands') {
    return { items: rankedCommands, source: 'commands-only', remoteFailed: false };
  }

  if (!query) {
    if (scope === 'lossless' || scope === 'downloaded') {
      const faceted = await safeBrowseFacets(
        '',
        {
          losslessOnly: scope === 'lossless',
          downloadedOnly: scope === 'downloaded',
        },
        15,
      );
      const trackItems: SpotlightItem[] = faceted.tracks.map((track) => ({
        kind: 'track',
        trackId: asTrackId(track.id),
        track,
      }));
      return { items: trackItems, source: 'local', remoteFailed: false };
    }
    if (scope === 'all') {
      return { items: rankedCommands, source: 'commands-only', remoteFailed: false };
    }
    return { items: [], source: 'local', remoteFailed: false };
  }

  if (scope === 'lossless' || scope === 'downloaded') {
    const faceted = await safeBrowseFacets(
      query,
      {
        losslessOnly: scope === 'lossless',
        downloadedOnly: scope === 'downloaded',
      },
      15,
    );
    const items: SpotlightItem[] = faceted.tracks.map((track) => ({
      kind: 'track',
      trackId: asTrackId(track.id),
      track,
    }));
    return { items, source: 'local', remoteFailed: false };
  }

  const wantsTracks = scope === 'all' || scope === 'tracks';
  const wantsAlbums = scope === 'all' || scope === 'albums';
  const wantsArtists = scope === 'all' || scope === 'artists';
  const wantsPlaylists = scope === 'all' || scope === 'playlists';

  const perBucketLimit = scope === 'all' ? 5 : 15;

  const [localResults, playlistRows] = await Promise.all([
    wantsTracks || wantsAlbums || wantsArtists
      ? safeSearchLocal(query, perBucketLimit)
      : Promise.resolve(emptySearchResults()),
    wantsPlaylists ? safeSearchPlaylists(query, perBucketLimit) : Promise.resolve([]),
  ]);

  let source: 'local' | 'server' = 'local';
  let remoteFailed = false;
  let tracks = wantsTracks ? localResults.tracks.slice(0, perBucketLimit) : [];
  let albums = wantsAlbums ? localResults.albums.slice(0, perBucketLimit) : [];
  let artists = wantsArtists ? localResults.artists.slice(0, perBucketLimit) : [];
  const playlists = wantsPlaylists ? playlistRows.slice(0, perBucketLimit) : [];

  const localMusicCount = tracks.length + albums.length + artists.length + playlists.length;
  if (localMusicCount === 0 && (wantsTracks || wantsAlbums || wantsArtists)) {
    try {
      const remote = await searchRemote(query);
      source = 'server';
      tracks = wantsTracks ? remote.tracks.slice(0, perBucketLimit) : [];
      albums = wantsAlbums ? remote.albums.slice(0, perBucketLimit) : [];
      artists = wantsArtists ? remote.artists.slice(0, perBucketLimit) : [];
    } catch {
      remoteFailed = true;
    }
  }

  const items: SpotlightItem[] = [];
  const topMatch = scope === 'all' ? pickTopMatch(query, tracks, albums, artists, playlists) : null;
  if (topMatch) {
    items.push(topMatch);
  }

  for (const track of tracks) {
    if (!isTopMatchDuplicate(topMatch, 'track', track.id)) {
      items.push({ kind: 'track', trackId: asTrackId(track.id), track });
    }
  }
  for (const album of albums) {
    if (!isTopMatchDuplicate(topMatch, 'album', album.id)) {
      items.push({ kind: 'album', albumId: asAlbumId(album.id), album });
    }
  }
  for (const artist of artists) {
    if (!isTopMatchDuplicate(topMatch, 'artist', artist.id)) {
      items.push({ kind: 'artist', artistId: asArtistId(artist.id), artist });
    }
  }
  for (const playlist of playlists) {
    if (!isTopMatchDuplicate(topMatch, 'playlist', playlist.id)) {
      items.push({ kind: 'playlist', playlistId: asPlaylistId(playlist.id), playlist });
    }
  }

  if (scope === 'all') {
    items.push(...rankedCommands);
  }

  return { items, source, remoteFailed };
}
