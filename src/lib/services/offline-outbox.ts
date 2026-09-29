import { invoke } from '@tauri-apps/api/core';
import { toast } from '$lib/stores/toast.svelte';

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
 * - Snapshot = track ids of the last known-good SERVER state (registered by
 *   the playlist page after a load). Enqueue attaches it to the queued row;
 *   flush re-fetches the server playlist and discards every queued mutation
 *   for it if another client changed it (never clobber).
 * - Ceiling: no snapshot (playlist page not opened this session) ⇒ ops replay
 *   best-effort without a conflict check.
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
  window.addEventListener('online', () => void flushOfflineMutations());
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'visible') void flushOfflineMutations();
  });
}
