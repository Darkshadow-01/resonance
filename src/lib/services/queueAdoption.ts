import type { AdoptedQueue, PersistedQueue, ServerQueue } from './types';

/**
 * The browser demo's port of the queue adoption rule.
 *
 * Authoritative copy: `adopt_queue_state` in `resonance-core/src/player.rs`.
 * The browser shim has no Rust, so it keeps this clone in step; the shared
 * fixture in `test-vectors/queue-adoption.json` runs against both. Types may
 * be imported, but this module stays runtime-portable: no Tauri, no DOM, no
 * closures over module state, so the e2e shim can serialise it if it ever
 * needs to.
 */
export function adoptQueueState(
  local: PersistedQueue | null | undefined,
  server: ServerQueue | null | undefined,
): AdoptedQueue | null {
  if (server && server.tracks.length > 0) {
    const index = server.index ?? 0;
    const resumeSeconds = server.position_ms > 0 ? server.position_ms / 1000 : null;
    const resumeTrackId =
      resumeSeconds !== null && index >= 0 && index < server.tracks.length
        ? (server.tracks[index]?.id ?? null)
        : null;

    return {
      source: 'server',
      tracks: server.tracks,
      index,
      shuffle: local?.shuffle ?? false,
      repeat: local?.repeat ?? 'off',
      resume_seconds: resumeSeconds,
      resume_track_id: resumeTrackId,
    };
  }

  if (!local || local.tracks.length === 0) return null;

  return {
    source: 'local',
    tracks: local.tracks,
    index: local.index,
    shuffle: local.shuffle,
    repeat: local.repeat,
    resume_seconds: null,
    resume_track_id: null,
  };
}
