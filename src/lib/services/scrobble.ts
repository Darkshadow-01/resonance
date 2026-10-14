import { invoke } from '@tauri-apps/api/core';
import { getScrobbleEnabled } from './prefs';
import { sanitizeErrorMessage } from '$lib/utils/redact';

/**
 * Last.fm rule: track > 30s, played ≥ half duration OR 4 minutes (whichever first).
 * threshold = min(half, 240s).
 */
export function isScrobbleEligible(durationSec: number, positionSec: number): boolean {
  if (!Number.isFinite(durationSec) || durationSec <= 30) return false;
  const threshold = Math.min(durationSec * 0.5, 240);
  return positionSec >= threshold;
}

/** Now Playing notification (submission=false). Fire-and-forget; never retried. */
export async function notifyNowPlaying(trackId: string): Promise<void> {
  if (!getScrobbleEnabled()) return;
  try {
    await invoke('now_playing', { trackId });
  } catch {
    // Non-critical; do not retry per Last.fm best practice.
  }
}

/** Permanent scrobble (submission=true). Queued in Rust with retry on network failure. */
export async function submitScrobble(trackId: string, timeMs: number): Promise<void> {
  if (!getScrobbleEnabled()) return;
  try {
    await invoke('submit_scrobble', { trackId, timeMs });
  } catch (e) {
    console.error('Scrobble enqueue failed:', sanitizeErrorMessage(e));
  }
}

/** Flush any queued scrobbles (call after enqueue / on startup). */
export async function flushScrobbles(): Promise<void> {
  if (!getScrobbleEnabled()) return;
  try {
    await invoke('flush_scrobbles');
  } catch {
    // Leave queue for next flush.
  }
}
