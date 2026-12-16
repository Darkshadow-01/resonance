import type { AlbumRow, ArtistRow, BrowseFacetsParams, SearchResults, TrackRow } from './types';

/**
 * The facet predicate for the demo library.
 *
 * The SQL path is authoritative (`queries/discovery.rs`,
 * `browse_library_facets_inner`): genre and year are inherited from the album
 * for tracks, lossless is a path extension, downloaded is a completed track
 * download. This mirrors it for the browser shim so the fixture in
 * `test-vectors/facet-conformance.json` can be the cross-language contract.
 */
export interface DemoLibrary {
  artists: ArtistRow[];
  albums: AlbumRow[];
  tracks: TrackRow[];
  downloadedTrackIds: string[];
}

const SEARCH_PAGE = 30;
const SEARCH_PAGE_MAX = 100;

const LOSSLESS_EXTENSIONS = ['.flac', '.wav', '.aiff', '.aif', '.alac', '.dsf', '.dff'];
const LOSSLESS_SUFFIXES = new Set(['flac', 'wav', 'aiff', 'aif', 'alac', 'dsf', 'dff']);

function isLosslessTrack(track: TrackRow): boolean {
  const suffix = (track.suffix ?? '').trim().toLowerCase().replace(/^\./, '');
  if (suffix && LOSSLESS_SUFFIXES.has(suffix)) return true;
  if (typeof track.bit_depth === 'number' && track.bit_depth > 16) return true;
  const lower = (track.path ?? '').toLowerCase();
  return LOSSLESS_EXTENSIONS.some((extension) => lower.endsWith(extension));
}

function byName(a: string | null, b: string | null): number {
  const left = (a ?? '').toLowerCase();
  const right = (b ?? '').toLowerCase();
  return left < right ? -1 : left > right ? 1 : 0;
}

export function browseFacets(lib: DemoLibrary, params: BrowseFacetsParams): SearchResults {
  const query = (params.query ?? '').trim().toLowerCase();
  const section = params.section ?? 'all';
  const limit = Math.max(1, Math.min(SEARCH_PAGE_MAX, params.limit ?? SEARCH_PAGE));
  const offset = Math.max(0, params.offset ?? 0);
  const genre = (params.genre ?? '').trim().toLowerCase();
  const decade = typeof params.decade === 'number' ? Math.floor(params.decade / 10) * 10 : null;
  const losslessOnly = Boolean(params.losslessOnly);
  const downloadedOnly = Boolean(params.downloadedOnly);
  const hasFacets = Boolean(genre || decade !== null || losslessOnly || downloadedOnly);

  if (!query && !hasFacets) {
    return {
      artists: [],
      albums: [],
      tracks: [],
      has_more: { artists: false, albums: false, tracks: false },
    };
  }

  const downloadedIds = new Set(lib.downloadedTrackIds);
  const albumYear = new Map(lib.albums.map((album) => [album.id, album.year]));
  const albumGenre = new Map(lib.albums.map((album) => [album.id, album.genre]));
  const hit = (value: string | null | undefined) =>
    !query || (!!value && value.toLowerCase().includes(query));

  // Facets alone, no query: SQL applies these inside the artist/album EXISTS
  // subqueries, where the FTS query does not reach.
  const trackFacets = (track: TrackRow): boolean => {
    const inheritedYear = track.album_id ? albumYear.get(track.album_id) : null;
    const inheritedGenre = track.album_id ? albumGenre.get(track.album_id) : null;
    const trackGenre = (track.genre ?? inheritedGenre ?? '').toLowerCase();
    if (genre && trackGenre !== genre) return false;
    const year = track.year ?? inheritedYear ?? null;
    if (decade !== null && (typeof year !== 'number' || Math.floor(year / 10) * 10 !== decade)) {
      return false;
    }
    if (downloadedOnly && !downloadedIds.has(track.id)) return false;
    if (losslessOnly && !isLosslessTrack(track)) return false;
    return true;
  };

  // Albums' EXISTS subquery in SQL applies only the track-level download and
  // lossless clauses; genre/year are tested on the album's own columns. A
  // track whose genre overrides its album's must not hide that album.
  const albumTrackFacets = (track: TrackRow): boolean => {
    if (downloadedOnly && !downloadedIds.has(track.id)) return false;
    if (losslessOnly && !isLosslessTrack(track)) return false;
    return true;
  };

  const matchingTracks = lib.tracks.filter(
    (track) => trackFacets(track) && (hit(track.title) || hit(track.artist) || hit(track.album)),
  );

  const matchingAlbumIds = new Set(
    lib.tracks
      .filter(albumTrackFacets)
      .map((track) => track.album_id)
      .filter((id): id is string => !!id),
  );
  const matchingArtistIds = new Set(
    lib.tracks
      .filter(trackFacets)
      .map((track) => track.artist_id)
      .filter((id): id is string => !!id),
  );

  const matchingAlbums = lib.albums.filter((album) => {
    if (!hit(album.name) && !hit(album.artist)) return false;
    if (genre && (album.genre ?? '').toLowerCase() !== genre) return false;
    if (
      decade !== null &&
      (typeof album.year !== 'number' || Math.floor(album.year / 10) * 10 !== decade)
    ) {
      return false;
    }
    if ((losslessOnly || downloadedOnly) && !matchingAlbumIds.has(album.id)) return false;
    return true;
  });
  const matchingArtists = lib.artists.filter((artist) => {
    if (!hit(artist.name)) return false;
    if (hasFacets && !matchingArtistIds.has(artist.id)) return false;
    return true;
  });

  const orderedArtists = matchingArtists
    .map((row, index) => ({ row, index }))
    .sort((a, b) => byName(a.row.name, b.row.name) || a.index - b.index)
    .map(({ row }) => row);
  const orderedAlbums = matchingAlbums
    .map((row, index) => ({ row, index }))
    .sort((a, b) => {
      const left = a.row.created;
      const right = b.row.created;
      if (left === right) return b.index - a.index;
      if (left === null) return 1;
      if (right === null) return -1;
      return left < right ? 1 : -1;
    })
    .map(({ row }) => row);
  const orderedTracks = matchingTracks
    .map((row, index) => ({ row, index }))
    .sort(
      (a, b) =>
        byName(a.row.album, b.row.album) ||
        (a.row.track ?? 0) - (b.row.track ?? 0) ||
        byName(a.row.title, b.row.title) ||
        a.index - b.index,
    )
    .map(({ row }) => row);

  const slice = <T>(rows: T[]) => ({
    rows: rows.slice(offset, offset + limit),
    has_more: offset + limit < rows.length,
  });
  const artists =
    section === 'all' || section === 'artists'
      ? slice(orderedArtists)
      : { rows: [], has_more: false };
  const albums =
    section === 'all' || section === 'albums'
      ? slice(orderedAlbums)
      : { rows: [], has_more: false };
  const tracks =
    section === 'all' || section === 'tracks'
      ? slice(orderedTracks)
      : { rows: [], has_more: false };

  return {
    artists: artists.rows,
    albums: albums.rows,
    tracks: tracks.rows,
    has_more: { artists: artists.has_more, albums: albums.has_more, tracks: tracks.has_more },
  };
}
