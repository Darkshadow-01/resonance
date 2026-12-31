import { invoke } from '@tauri-apps/api/core';
import { toast } from '$lib/stores/toast.svelte';
import { sanitizeErrorMessage } from '$lib/utils/redact';
import { connectivity } from '$lib/stores/connectivity.svelte';

export type FlushReport = {
  flushed: number;
  failed: number;
  dropped: number;
  droppedPlaylists: number;
  skipped: number;
  conflicts: string[];
  touchedPlaylists: string[];
};

/**
 * Durable offline outbox (`offline_mutations` SQLite table).
 *
 * Star and playlist mutations that fail while offline are persisted by the
 * backend together with the local library change (one transaction), so they
 * survive restart. This module owns the flush triggers and the playlist
 * snapshots used for conflict detection:
 *
 * - Snapshot = track ids of the last SERVER-observed state. The backend
 *   persists it from sync/smart-refresh responses and confirmed mutations
 *   (`playlist_snapshots`); the in-memory map is a fallback for a DB that has
 *   none yet. Enqueue attaches it to the queued row; flush re-fetches the
 *   server playlist and discards every queued mutation for it if another
 *   client changed it (never clobber).
 * - `playlist_tracks` is optimistically mutated at enqueue, so it is never a
 *   snapshot source: only the persisted copy or a confirmed post-op state is.
 * - Ceiling: no snapshot at all (never observed on this server) ⇒ ops replay
 *   best-effort; layer 2 checks adds at flush.
 * - Cleared for a server on switch/logout/remove/wipe so a queued op can
 *   never replay against the wrong server.
 */
const snapshots = new Map<string, string[]>();

/** Playlist page registers ids after a successful server load. */
export function registerPlaylistSnapshot(playlistId: string, trackIds: string[]): void {
  snapshots.set(playlistId, [...trackIds]);
}

export function getPlaylistSnapshot(playlistId: string): string[] | undefined {
  const snap = snapshots.get(playlistId);
  return snap ? [...snap] : undefined;
}

export function setPlaylistSnapshot(playlistId: string, trackIds: string[]): void {
  snapshots.set(playlistId, [...trackIds]);
}

export function deletePlaylistSnapshot(playlistId: string): void {
  snapshots.delete(playlistId);
}

/** Drop all snapshots (server switch / logout / wipe). */
export function clearPlaylistSnapshots(): void {
  snapshots.clear();
}

/** Persisted server-observed order for the active server, if any. */
export async function loadPersistedPlaylistSnapshot(
  playlistId: string,
): Promise<string[] | undefined> {
  try {
    const ids = await invoke<string[] | null>('get_playlist_snapshot', { playlistId });
    return ids ?? undefined;
  } catch (e) {
    console.error('[outbox] failed to read persisted playlist snapshot', sanitizeErrorMessage(e));
    return undefined;
  }
}

/**
 * The baseline a queued mutation carries. Persisted wins: it is only ever
 * built from server responses or confirmed post-op state, while the session
 * map can be seeded from optimistically mutated `playlist_tracks`.
 */
export async function resolvePlaylistSnapshot(playlistId: string): Promise<string[] | undefined> {
  return (await loadPersistedPlaylistSnapshot(playlistId)) ?? getPlaylistSnapshot(playlistId);
}

/** Persist a confirmed server order. Callers must not turn a failure into a re-enqueue. */
export async function savePlaylistSnapshot(playlistId: string, trackIds: string[]): Promise<void> {
  await invoke('save_playlist_snapshot', { playlistId, trackIds });
}

/** Persist a mutation the backend just rejected (offline). */
export async function enqueueMutation(args: {
  entityType: string;
  entityId: string;
  opType: string;
  payload: string;
}): Promise<void> {
  await invoke('enqueue_mutation', {
    entityType: args.entityType,
    entityId: args.entityId,
    opType: args.opType,
    payload: args.payload,
  });
}

/** Drop queued rows for one server (pass the OUTGOING server id). */
export async function clearOfflineMutations(serverId: string): Promise<void> {
  if (!serverId) return;
  await invoke('clear_mutations_for_server', { serverId });
}

/**
 * Flush the active server's outbox. Playlist conflicts and playlist drops are
 * surfaced as toasts; star failures drop silently (refreshStarred reconciles).
 * Concurrent calls share one in-flight flush. Returns null when the flush
 * could not run (not authenticated / backend not ready) — rows stay queued.
 */
let inFlight: Promise<FlushReport | null> | null = null;

export function flushOfflineMutations(): Promise<FlushReport | null> {
  inFlight ??= runFlush().finally(() => {
    inFlight = null;
  });
  return inFlight;
}

async function runFlush(): Promise<FlushReport | null> {
  if (!connectivity.online) return null;
  try {
    const report = await invoke<FlushReport>('flush_pending_mutations');
    for (const id of [...report.conflicts, ...report.touchedPlaylists]) {
      // Server state moved (flushed or discarded): the cached snapshot is stale.
      snapshots.delete(id);
    }
    if (report.conflicts.length > 0) {
      const n = report.conflicts.length;
      toast.showToast({
        type: 'error',
        title: 'Playlist changed on server',
        message: `Discarded ${n} queued playlist change${n === 1 ? '' : 's'} — refresh to see the current playlist.`,
      });
    }
    if (report.droppedPlaylists > 0) {
      toast.showToast({
        type: 'error',
        title: 'Playlist change failed',
        message: 'A queued playlist change was rejected by the server and dropped.',
      });
    }
    return report;
  } catch {
    // Not authenticated yet or backend unavailable — keep rows queued.
    return null;
  }
}

if (typeof window !== 'undefined') {
  // Reconnect is owned by the root layout so it can flush outbox + scrobbles
  // and reconcile the synced catalog in one pass; only resuming the page
  // needs its own trigger.
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'visible' && connectivity.online) void flushOfflineMutations();
  });
}
