import type { AlbumRow, ArtistRow, TrackRow, PlaylistRow } from './types';

/**
 * Sorting for library lists.
 *
 * HONESTY NOTE (ticket 31): the surfaces below now sort **in SQL** — the
 * `SortChoice` is forwarded as `sort_by`/`sort_dir` args in `queries.ts` and
 * Rust allowlists them into fixed ORDER BY clauses. The comparators here are
 * kept as the client-side fallback for the two Browse surfaces the backend
 * deliberately does not sort (`getGenres`/`getYears` chips and
 * `getAlbumsByGenre`/`getAlbumsByYear` lists), and as the specifier of each
 * surface's default order (must match the server's default ORDER BY).
 *
 * Design rules:
 * - `sortRows` always returns a NEW array (pages keep their source order,
 *   which is also the server's default order).
 * - Missing values (`null` / `undefined` / `''`) sort LAST in both
 *   directions, so flipping direction never hides incomplete rows.
 * - `Intl.Collator` with `numeric: true` so "Track 2" < "Track 10" and
 *   casing/punctuation differences don't reorder titles.
 */

export type SortDirection = 'asc' | 'desc';

/** One entry in a SortControl dropdown. */
export interface SortOption {
  /** Stable identifier — also the persisted preference value. */
  value: string;
  /** Direction-neutral label ("Date added", never "Recently added"). */
  label: string;
}

/** Current sort of a surface: which key + which direction. */
export interface SortChoice {
  key: string;
  dir: SortDirection;
}

/**
 * Direction each sort key starts with when the user *switches* to it.
 * "When" keys read newest-first, count metrics read biggest-first (an
 * ascending count list opens with every zero), and text reads A→Z. Unknown
 * keys fall back to `asc` (safe: never silently reverses an existing list).
 */
const KEY_DEFAULT_DIRS: Record<string, SortDirection> = {
  added: 'desc',
  starred: 'desc',
  created: 'desc',
  downloaded: 'desc',
  year: 'desc',
  albums: 'desc',
  tracks: 'desc',
  title: 'asc',
  artist: 'asc',
  name: 'asc',
  genre: 'asc',
  album: 'asc',
};

/** Default direction for a sort key — see KEY_DEFAULT_DIRS. */
export function defaultDirForKey(key: string): SortDirection {
  return KEY_DEFAULT_DIRS[key] ?? 'asc';
}

const collator = new Intl.Collator(undefined, {
  sensitivity: 'base',
  numeric: true,
});

type Comparable = string | number | null | undefined;

/** ISO date strings from the DB compare correctly as epoch millis. */
function toDate(value: string): number | null {
  const parsed = Date.parse(value);
  return Number.isNaN(parsed) ? null : parsed;
}

function isMissing(value: Comparable): boolean {
  return value === null || value === undefined || value === '';
}

/**
 * Comparator over one extracted field, honouring `dir` and pinning missing
 * values to the end regardless of direction.
 */
function compareBy<T>(
  get: (row: T) => Comparable,
  dir: SortDirection,
  kind: 'text' | 'number' | 'date',
): (a: T, b: T) => number {
  const factor = dir === 'desc' ? -1 : 1;
  return (a, b) => {
    const av = get(a);
    const bv = get(b);
    const aMissing = isMissing(av);
    const bMissing = isMissing(bv);
    if (aMissing && bMissing) return 0;
    if (aMissing) return 1; // always last
    if (bMissing) return -1;

    let cmp: number;
    if (kind === 'number') {
      cmp = (av as number) - (bv as number);
    } else if (kind === 'date') {
      const at = toDate(String(av));
      const bt = toDate(String(bv));
      if (at !== null && bt !== null) cmp = at - bt;
      else if (at === null && bt === null) cmp = collator.compare(String(av), String(bv));
      else cmp = at === null ? 1 : -1; // unparseable dates count as missing
    } else {
      cmp = collator.compare(String(av), String(bv));
    }
    return factor * cmp;
  };
}

/**
 * Stable copy-sort. Array.prototype.sort is spec-stable, so equal keys keep
 * their input (server) order.
 */
export function sortRows<T>(rows: readonly T[], compare: ((a: T, b: T) => number) | null): T[] {
  if (!compare) return [...rows];
  return [...rows].sort(compare);
}

/** True when `key` is one of `options` — guards stale persisted prefs. */
export function isKnownSortKey(key: string, options: readonly SortOption[]): boolean {
  return options.some((o) => o.value === key);
}

// ---------------------------------------------------------------------------
// Album grids (home albums, genre page, year page, artist page, starred)
// ---------------------------------------------------------------------------

export const ALBUM_SORT_OPTIONS: readonly SortOption[] = [
  { value: 'added', label: 'Date added' },
  { value: 'title', label: 'Title' },
  { value: 'artist', label: 'Artist' },
  { value: 'year', label: 'Year' },
  { value: 'genre', label: 'Genre' },
];

/** Server order for `getAllAlbums` / genre / year queries: `created DESC`. */
export const ALBUM_SORT_DEFAULT: SortChoice = { key: 'added', dir: 'desc' };

/** Server order for `getAlbumsByArtist`: `year DESC`. */
export const ARTIST_ALBUMS_SORT_DEFAULT: SortChoice = { key: 'year', dir: 'desc' };

/** Starred album lists ship from the server as `starred DESC`. */
export const STARRED_ALBUM_SORT_OPTIONS: readonly SortOption[] = [
  { value: 'starred', label: 'Date added to Favorites' },
  ...ALBUM_SORT_OPTIONS.filter((o) => o.value !== 'added'),
];

export const STARRED_ALBUM_SORT_DEFAULT: SortChoice = { key: 'starred', dir: 'desc' };

export function albumComparator(
  key: string,
  dir: SortDirection,
): (a: AlbumRow, b: AlbumRow) => number {
  switch (key) {
    case 'title':
      return compareBy((a) => a.name, dir, 'text');
    case 'artist':
      return compareBy((a) => a.artist, dir, 'text');
    case 'year':
      return compareBy((a) => a.year, dir, 'number');
    case 'genre':
      return compareBy((a) => a.genre, dir, 'text');
    case 'starred':
      return compareBy((a) => a.starred, dir, 'date');
    case 'added':
    default:
      return compareBy((a) => a.created, dir, 'date');
  }
}

// ---------------------------------------------------------------------------
// Artists
// ---------------------------------------------------------------------------

export const ARTIST_SORT_OPTIONS: readonly SortOption[] = [
  { value: 'name', label: 'Name' },
  { value: 'albums', label: 'Album count' },
];

/** Server order for `getAllArtists`: `name COLLATE NOCASE`. */
export const ARTIST_SORT_DEFAULT: SortChoice = { key: 'name', dir: 'asc' };

export const STARRED_ARTIST_SORT_OPTIONS: readonly SortOption[] = [
  { value: 'starred', label: 'Date added to Favorites' },
  ...ARTIST_SORT_OPTIONS,
];

export const STARRED_ARTIST_SORT_DEFAULT: SortChoice = { key: 'starred', dir: 'desc' };

export function artistComparator(
  key: string,
  dir: SortDirection,
): (a: ArtistRow, b: ArtistRow) => number {
  switch (key) {
    case 'albums':
      return compareBy((a) => a.album_count, dir, 'number');
    case 'starred':
      return compareBy((a) => a.starred, dir, 'date');
    case 'name':
    default:
      return compareBy((a) => a.name, dir, 'text');
  }
}

// ---------------------------------------------------------------------------
// Tracks (starred list — album/playlist detail keep their server order)
// ---------------------------------------------------------------------------

export const TRACK_SORT_OPTIONS: readonly SortOption[] = [
  { value: 'starred', label: 'Date added to Favorites' },
  { value: 'title', label: 'Title' },
  { value: 'artist', label: 'Artist' },
  { value: 'year', label: 'Year' },
  { value: 'genre', label: 'Genre' },
];

export const TRACK_SORT_DEFAULT: SortChoice = { key: 'starred', dir: 'desc' };

export function trackComparator(
  key: string,
  dir: SortDirection,
): (a: TrackRow, b: TrackRow) => number {
  switch (key) {
    case 'title':
      return compareBy((a) => a.title, dir, 'text');
    case 'artist':
      return compareBy((a) => a.artist, dir, 'text');
    case 'year':
      return compareBy((a) => a.year, dir, 'number');
    case 'genre':
      return compareBy((a) => a.genre, dir, 'text');
    case 'starred':
    default:
      return compareBy((a) => a.starred, dir, 'date');
  }
}

// ---------------------------------------------------------------------------
// Playlists
// ---------------------------------------------------------------------------

export const PLAYLIST_SORT_OPTIONS: readonly SortOption[] = [
  { value: 'name', label: 'Name' },
  { value: 'created', label: 'Date created' },
  { value: 'tracks', label: 'Track count' },
];

/** Server order for `getPlaylists`: `name COLLATE NOCASE`. */
export const PLAYLIST_SORT_DEFAULT: SortChoice = { key: 'name', dir: 'asc' };

export function playlistComparator(
  key: string,
  dir: SortDirection,
): (a: PlaylistRow, b: PlaylistRow) => number {
  switch (key) {
    case 'created':
      return compareBy((a) => a.created, dir, 'date');
    case 'tracks':
      return compareBy((a) => a.song_count, dir, 'number');
    case 'name':
    default:
      return compareBy((a) => a.name, dir, 'text');
  }
}

// ---------------------------------------------------------------------------
// Browse page chip lists (genres + years) and downloads
// ---------------------------------------------------------------------------

export interface GenreChip {
  genre: string;
  album_count: number;
}

export interface YearChip {
  year: number;
  album_count: number;
}

export const GENRE_CHIP_SORT_OPTIONS: readonly SortOption[] = [
  { value: 'name', label: 'Name' },
  { value: 'albums', label: 'Album count' },
];

/** Server order for `getGenres`: `genre COLLATE NOCASE`. */
export const GENRE_CHIP_SORT_DEFAULT: SortChoice = { key: 'name', dir: 'asc' };

export function genreChipComparator(
  key: string,
  dir: SortDirection,
): (a: GenreChip, b: GenreChip) => number {
  switch (key) {
    case 'albums':
      return compareBy((a) => a.album_count, dir, 'number');
    case 'name':
    default:
      return compareBy((a) => a.genre, dir, 'text');
  }
}

export const YEAR_CHIP_SORT_OPTIONS: readonly SortOption[] = [
  { value: 'year', label: 'Year' },
  { value: 'albums', label: 'Album count' },
];

/** Server order for `getYears`: `year DESC`. */
export const YEAR_CHIP_SORT_DEFAULT: SortChoice = { key: 'year', dir: 'desc' };

export function yearChipComparator(
  key: string,
  dir: SortDirection,
): (a: YearChip, b: YearChip) => number {
  switch (key) {
    case 'albums':
      return compareBy((a) => a.album_count, dir, 'number');
    case 'year':
    default:
      return compareBy((a) => a.year, dir, 'number');
  }
}

export interface DownloadedTrackLike {
  title: string;
  artist: string;
  album: string;
  downloaded_at: string;
}

export const DOWNLOAD_SORT_OPTIONS: readonly SortOption[] = [
  { value: 'downloaded', label: 'Date downloaded' },
  { value: 'title', label: 'Title' },
  { value: 'artist', label: 'Artist' },
  { value: 'album', label: 'Album' },
];

/** Server order for `get_downloaded_tracks`: `downloaded_at DESC`. */
export const DOWNLOAD_SORT_DEFAULT: SortChoice = { key: 'downloaded', dir: 'desc' };

export function downloadComparator(
  key: string,
  dir: SortDirection,
): (a: DownloadedTrackLike, b: DownloadedTrackLike) => number {
  switch (key) {
    case 'title':
      return compareBy((a) => a.title, dir, 'text');
    case 'artist':
      return compareBy((a) => a.artist, dir, 'text');
    case 'album':
      return compareBy((a) => a.album, dir, 'text');
    case 'downloaded':
    default:
      return compareBy((a) => a.downloaded_at, dir, 'date');
  }
}
