import { invoke } from '@tauri-apps/api/core';
import type { TrackRow } from './types';
import { sanitizeErrorMessage } from '$lib/utils/redact';
import { getDiscoverPicks, getTracksByAlbum } from './queries';
import { shuffle } from '../utils/shuffle';
import { recordIpc } from './metrics';

/**
 * Ticket 40 — the IPC p95 sample point: each discovery command's round trip is
 * timed into the metrics ring. The `invoke(...)` literals stay exactly where
 * they were (the command-contract test greps for them by name), so only the
 * timing wrapper moved. Widen the sample by wrapping another service's calls
 * the same way.
 */
async function timed<T>(run: () => Promise<T>): Promise<T> {
  const startedAt = performance.now();
  try {
    return await run();
  } finally {
    recordIpc(performance.now() - startedAt);
  }
}

/**
 * Provenance of a discovery payload — mirrored from `DiscoverySource` in
 * `src-tauri/src/commands/discovery.rs`; change both.
 *
 * - `'server'` — the server answered; `tracks`/`entries` are real data.
 * - `'unsupported'` — the server does not implement this optional endpoint.
 *   This is **not** an error: the UI hides/degrades the shelf instead of
 *   showing a failure.
 *
 * A genuine failure (auth, transport, parse) rejects the returned promise —
 * `unsupported` is only ever a typed, resolved value, so callers can always
 * tell "server can't do this" apart from "something broke".
 *
 * Ticket 34's fifth surface, **similar artists, is deliberately absent**: the
 * `getArtistInfo`/`getArtistInfo2` payload only parses `biography` and
 * `largeImageUrl` (`ArtistInfo2` in `src-tauri` has no similar-artists field),
 * so there is no data to surface — an empty "similar artists" list would be
 * exactly the fake UI this service refuses to build.
 */
export type RemoteSource = 'server' | 'unsupported';

export interface DiscoverySongs {
  source: RemoteSource;
  tracks: TrackRow[];
}

export interface NowPlayingEntry {
  id: string;
  title: string;
  artist: string | null;
  album: string | null;
  duration: number;
  cover_art: string | null;
  username: string | null;
  player_name: string | null;
}

export interface NowPlayingResult {
  source: RemoteSource;
  entries: NowPlayingEntry[];
}

/**
 * Provenance for random tracks. `'local'` is a Fisher–Yates sample of the
 * synced library, used **only** when the server could not answer
 * (`unsupported` or a real error) — never alongside a server result.
 */
export type RandomSongsSource = 'server' | 'local' | 'unsupported';

export interface RandomSongsResult {
  source: RandomSongsSource;
  tracks: TrackRow[];
}

/** Shelf size. Mirrors the backend command's `count`/`size` argument. */
const DEFAULT_COUNT = 10;

/**
 * "More like this" for a track (`getSimilarSongs2`, falling back to
 * `getSimilarSongs` on the Rust side).
 */
export async function getSimilarSongs(
  trackId: string,
  count: number = DEFAULT_COUNT,
): Promise<DiscoverySongs> {
  return await timed(() => invoke<DiscoverySongs>('get_similar_songs_remote', { trackId, count }));
}

/** Artist "top songs" (`getTopSongs`). Requires the artist's display name. */
export async function getTopSongs(
  artistName: string,
  count: number = DEFAULT_COUNT,
): Promise<DiscoverySongs> {
  return await timed(() => invoke<DiscoverySongs>('get_top_songs_remote', { artistName, count }));
}

/** Server-wide "now playing" list (`getNowPlaying`). */
export async function getNowPlaying(): Promise<NowPlayingResult> {
  return await timed(() => invoke<NowPlayingResult>('get_now_playing_remote'));
}

/**
 * Random tracks from the server (`getRandomSongs`), degrading to a labelled
 * local sample when the server cannot answer.
 *
 * - `source: 'server'` — server data; use it directly.
 * - `source: 'local'` — server was unsupported or failed; tracks are a
 *   Fisher–Yates sample of the synced library and must be labelled as such.
 * - `source: 'unsupported'` — nothing to show; hide the shelf.
 *
 * If there is no local sample either, a genuine server error is re-thrown so
 * the UI can report it rather than silently showing an empty shelf.
 */
export async function getRandomSongs(size: number = DEFAULT_COUNT): Promise<RandomSongsResult> {
  let serverError: unknown = null;
  try {
    const remote = await timed(() => invoke<DiscoverySongs>('get_random_songs_remote', { size }));
    if (remote.source === 'server') return { source: 'server', tracks: remote.tracks };
    // `unsupported` — fall through to the local sample.
  } catch (e) {
    serverError = e;
    console.error('Remote random songs failed:', sanitizeErrorMessage(e));
  }

  const local = await sampleLocalTracks(size);
  if (local.length > 0) return { source: 'local', tracks: local };
  if (serverError) throw serverError;
  return { source: 'unsupported', tracks: [] };
}

/**
 * Fisher–Yates sample of locally synced tracks, drawn from the same random
 * album picks the Home shelf uses. Returns `[]` on any failure so a broken
 * local read never masks (or replaces) a server error.
 */
async function sampleLocalTracks(size: number): Promise<TrackRow[]> {
  try {
    const albums = await getDiscoverPicks();
    const pools = await Promise.all(albums.map((a) => getTracksByAlbum(a.id)));
    const all = pools.flat();
    if (all.length === 0) return [];
    return shuffle(all).slice(0, size);
  } catch (e) {
    console.error('Local random sample failed:', sanitizeErrorMessage(e));
    return [];
  }
}
