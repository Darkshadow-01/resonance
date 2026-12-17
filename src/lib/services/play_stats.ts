import { invoke } from '@tauri-apps/api/core';
import { sanitizeErrorMessage } from '$lib/utils/redact';
import { isScrobbleEligible } from './scrobble';
import { getRecentlyPlayed } from './queries';
import { getNowPlaying, getTopSongs } from './discovery';
import type { DiscoverySongs, NowPlayingResult } from './discovery';
import type { PlayedTrackRow, PlayStat } from './types';

/**
 * Ticket 17 — local play recording and server reconciliation.
 *
 * Local truth lives in the `tracks` table (`play_count` / `last_played_at`,
 * written by the `record_playback` command, wiped with the library). The
 * Subsonic-compatible server exposes NO play counts or timestamps anywhere —
 * `getTopSongs` is artist-scoped and returns plain `TrackRow`s, `getNowPlaying`
 * is pure presence — so reconciliation is presence-based (see
 * {@link remotePresenceStats}) and merge rules live in Rust
 * (`listening_history::merge_pair`: count = max, timestamp = later, null loses).
 */

/** Rows of local history pulled per reconciliation (shelf size + artist probes). */
const HISTORY_LIMIT = 12;
/** Distinct recent artists to probe with the artist-scoped top-songs call. */
const ARTIST_PROBES = 5;
const TOP_PER_ARTIST = 10;

/**
 * Record one local play. The threshold mirrors Last.fm/scrobble eligibility
 * (duration > 30s && position ≥ min(half, 240s)) — the same rule the Rust
 * unit tests document — so "played" means the same thing everywhere.
 *
 * Deliberately NOT gated on `getScrobbleEnabled()`: local history is device
 * truth and keeps working offline; last.fm submission is a separate opt-out.
 * Failures are logged, never surfaced — history is best-effort.
 */
export async function recordLocalPlay(
  trackId: string,
  durationSec: number,
  positionSec: number,
): Promise<void> {
  if (trackId === 'local') return; // pseudo-entries have no row to stamp
  if (!isScrobbleEligible(durationSec, positionSec)) return;
  try {
    await invoke('record_playback', { trackId, duration: durationSec, position: positionSec });
  } catch (e) {
    console.error('record_playback failed:', sanitizeErrorMessage(e));
  }
}

/**
 * Distinct artists behind the most recent local plays, most recent first.
 * Reconciliation probes exactly these: `getTopSongs` is artist-scoped, so
 * this is the only cheap way to ask the server about plays it may know
 * beyond the now-playing snapshot.
 */
export function topArtistsFromHistory(recent: PlayedTrackRow[], limit: number): string[] {
  const out: string[] = [];
  for (const row of recent ?? []) {
    const name = row.artist?.trim();
    if (!name || out.includes(name)) continue;
    out.push(name);
    if (out.length >= limit) break;
  }
  return out;
}

/**
 * Server presence → `PlayStat`s. No Subsonic endpoint carries counts or
 * timestamps, so a track seen on the server is credited ONE play with a
 * null timestamp:
 *   - merge-max means the local count can only ever rise — a device that
 *     played a track 5 times keeps 5;
 *   - a null stamp never invents a "last played" moment, and
 *     `get_recently_played` filters `last_played_at IS NOT NULL`, so a
 *     server-only track stays out of the shelf until this device plays it.
 */
export function presenceStats(ids: Iterable<string>): PlayStat[] {
  const seen = new Set<string>();
  const out: PlayStat[] = [];
  for (const id of ids) {
    if (!id || seen.has(id)) continue;
    seen.add(id);
    out.push({ track_id: id, play_count: 1, last_played_at: null });
  }
  return out;
}

/** Presence ids from the now-playing snapshot + artist-scoped top songs. */
export function remotePresenceStats(
  nowPlaying: NowPlayingResult | null | undefined,
  topSongs: Array<DiscoverySongs | null | undefined>,
): PlayStat[] {
  const ids: string[] = [];
  if (nowPlaying?.source === 'server') {
    for (const entry of nowPlaying.entries ?? []) ids.push(entry.id);
  }
  for (const songs of topSongs) {
    if (songs?.source === 'server') {
      for (const track of songs.tracks ?? []) ids.push(track.id);
    }
  }
  return presenceStats(ids);
}

/**
 * End-of-sync / resume reconciliation (ticket 17): ask the server what it
 * knows about plays and merge it into the local stats. Best-effort by
 * design — never rejects, never toasts; a failure (offline, unauthenticated,
 * unsupported endpoint) simply leaves local truth standing. Returns how many
 * local rows the backend updated.
 */
export async function reconcilePlayStats(): Promise<number> {
  try {
    // Local first: history picks the artist probes and is free (SQLite).
    const recent = (await getRecentlyPlayed(HISTORY_LIMIT)) ?? [];
    const [nowPlaying, ...tops] = await Promise.all([
      getNowPlaying(),
      ...topArtistsFromHistory(recent, ARTIST_PROBES).map((artist) =>
        getTopSongs(artist, TOP_PER_ARTIST),
      ),
    ]);
    const stats = remotePresenceStats(nowPlaying, tops);
    if (stats.length === 0) return 0;
    return await invoke<number>('apply_server_play_stats', { stats });
  } catch {
    return 0;
  }
}
