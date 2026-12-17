import type { RepeatMode } from './queue';

export interface ArtistRow {
  id: string;
  name: string;
  album_count: number | null;
  cover_art: string | null;
  starred: string | null;
}

export interface AlbumRow {
  id: string;
  name: string;
  artist: string;
  artist_id: string;
  song_count: number | null;
  duration: number | null;
  created: string | null;
  cover_art: string | null;
  year: number | null;
  genre: string | null;
  starred: string | null;
  /** Ticket 35 — 1..=5 server rating, null/absent = unrated (rating 0 clears).
   *  Optional only so pre-ticket fixtures keep type-checking; every backend
   *  list query (`queries/albums.rs`) selects it. */
  rating?: number | null;
}

export interface TrackRow {
  id: string;
  title: string;
  album: string | null;
  artist: string | null;
  track: number | null;
  year: number | null;
  genre: string | null;
  cover_art: string | null;
  size: number | null;
  duration: number;
  bit_rate: number | null;
  path: string | null;
  album_id: string | null;
  artist_id: string | null;
  starred: string | null;
  /** Ticket 35 — 1..=5 server rating, null/absent = unrated (rating 0 clears).
   *  Selected by every track list query (`queries/tracks.rs`), so a row read
   *  from the local library carries the server's value without a refetch. */
  rating?: number | null;
  track_gain?: number | null;
  album_gain?: number | null;
  track_peak?: number | null;
  album_peak?: number | null;
  bit_depth?: number | null;
  sampling_rate?: number | null;
  channel_count?: number | null;
  suffix?: string | null;
}

export interface PlaylistRow {
  id: string;
  name: string;
  comment: string | null;
  owner: string | null;
  song_count: number | null;
  duration: number | null;
  created: string | null;
  cover_art: string | null;
  /** Ticket 36 — server-declared smart playlist (Navidrome/OpenSubsonic
   *  extension). The backend always sends it; optional here so fixtures that
   *  predate the flag still type-check — `!!smart` is the supported reading. */
  smart?: boolean;
}

/**
 * Per-section "there is at least one more row" flags from paged local search
 * (`search_local`, ticket 16) — exact, never inferred from a full page.
 */
export interface SearchHasMore {
  artists: boolean;
  albums: boolean;
  tracks: boolean;
}

export interface SearchResults {
  artists: ArtistRow[];
  albums: AlbumRow[];
  tracks: TrackRow[];
  /**
   * Present only where the backend pages: local FTS search. Server `search3`
   * and `get_starred` return the same rows without a next-page signal, so
   * callers must treat this as optional rather than assume `false` means "end".
   */
  has_more?: SearchHasMore;
}

export interface QueuedTrackDto {
  id: string;
  title: string;
  artist: string;
  duration: number;
  cover_art: string | null;
  starred: string | null;
}

export interface QueueState {
  tracks: QueuedTrackDto[];
  index: number;
  shuffle: boolean;
  repeat_mode: string;
}

/** This device's persisted `queue_state` row, before adoption. */
export interface PersistedQueue {
  tracks: QueuedTrackDto[];
  index: number;
  shuffle: boolean;
  repeat: RepeatMode;
}

/** The server's saved play queue, before adoption. */
export interface ServerQueue {
  tracks: QueuedTrackDto[];
  index: number | null;
  position_ms: number;
}

/** Where the adopted queue came from. */
export type QueueSource = 'server' | 'local';

/** The queue to restore, as the core decided it. */
export interface AdoptedQueue {
  source: QueueSource;
  tracks: QueuedTrackDto[];
  /** Raw: the queue clamps it on restore. */
  index: number;
  shuffle: boolean;
  repeat: RepeatMode;
  /** The server's saved position only; local restores use the saved-position store. */
  resume_seconds: number | null;
  resume_track_id: string | null;
}

/**
 * Ticket 17 — one row of local play history (`get_recently_played`): the
 * track plus its local play stats. `last_played_at` is a SQLite
 * `datetime('now')` string (`YYYY-MM-DD HH:MM:SS`, UTC) or null when the
 * track was never played on this device.
 */
export interface PlayedTrackRow {
  id: string;
  title: string;
  album: string | null;
  artist: string | null;
  cover_art: string | null;
  duration: number;
  play_count: number;
  last_played_at: string | null;
}

/**
 * Ticket 17 — a track's play stats as exchanged with the reconciliation
 * command (`apply_server_play_stats`); mirrors Rust
 * `resonance_core::listening_history::PlayStat`.
 */
export interface PlayStat {
  track_id: string;
  play_count: number;
  last_played_at: string | null;
}

export type ComfortKind = 'album' | 'playlist' | 'artist';

export interface PinnedComfort {
  kind: ComfortKind;
  entity_id: string;
  title: string;
  subtitle: string | null;
  cover_art: string | null;
  sort_order: number;
  created_at: string;
}

export type QuietRitualId = 'unwind' | 'focus' | 'night_revisit';

export interface EqProfileDto {
  presetId: string;
  bands: number[];
}

export interface LocalMixData {
  id: 'on_repeat' | 'forgotten_favorites' | 'library_shuffle' | string;
  title: string;
  rule: string;
  tracks: TrackRow[];
}

export interface DecadeCount {
  decade: number;
  album_count: number;
  cover_art: string | null;
}

export interface DiscoveryGenre {
  genre: string;
  album_count: number;
  cover_art: string | null;
}

export interface LocalDiscoveryData {
  mixes: LocalMixData[];
  forgotten_albums: AlbumRow[];
  decades: DecadeCount[];
  top_genres: DiscoveryGenre[];
}

export interface SmartFilterQuery {
  genre: string | null;
  minYear: number | null;
  maxYear: number | null;
  favoritesOnly: boolean;
  downloadedOnly: boolean;
  losslessOnly: boolean;
  limit: number | null;
}

export interface BrowseFacetsParams {
  query?: string | null;
  section?: 'all' | 'artists' | 'albums' | 'tracks';
  genre?: string | null;
  decade?: number | null;
  losslessOnly?: boolean;
  downloadedOnly?: boolean;
  limit?: number;
  offset?: number;
}
