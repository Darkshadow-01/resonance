import { invoke } from '@tauri-apps/api/core';
import { getScrobbleEnabled } from './prefs';
import { connectivity } from '$lib/stores/connectivity.svelte';
import { sanitizeErrorMessage } from '$lib/utils/redact';

/**
 * The Last.fm eligibility threshold (seconds) for a track duration, or null
 * when it is too short to ever count.
 *
 * **The rule is the core's** — the webview asks for it once per duration
 * instead of copying `min(half, 240s)` here.
 */
export async function scrobbleThreshold(durationSec: number): Promise<number | null> {
  return await invoke<number | null>('scrobble_threshold', { duration: durationSec });
}

/** Now Playing notification (submission=false). Fire-and-forget; never retried. */
export async function notifyNowPlaying(trackId: string): Promise<void> {
  if (!getScrobbleEnabled() || !connectivity.online) return;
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
    if (connectivity.online) {
      await invoke('submit_scrobble', { trackId, timeMs });
    } else {
      // Offline: queue only — no doomed network attempt, and the row stays
      // immediately due for the reconnect flush.
      await invoke('queue_scrobble', { trackId, timeMs });
    }
  } catch (e) {
    console.error('Scrobble enqueue failed:', sanitizeErrorMessage(e));
  }
}

/** Flush any queued scrobbles (call after enqueue / on startup). */
export async function flushScrobbles(): Promise<void> {
  if (!getScrobbleEnabled() || !connectivity.online) return;
  try {
    await invoke('flush_scrobbles');
  } catch {
    // Leave queue for next flush.
  }
}
