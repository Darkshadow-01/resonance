import { invoke } from '@tauri-apps/api/core';
import { toast } from '$lib/stores/toast.svelte';
import { sanitizeErrorMessage } from '$lib/utils/redact';
import {
  deletePlaylistSnapshot,
  enqueueMutation,
  flushOfflineMutations,
  resolvePlaylistSnapshot,
  savePlaylistSnapshot,
  setPlaylistSnapshot,
} from './offline-outbox';

export type PlaylistOp = {
  kind: 'create' | 'rename' | 'delete' | 'add-track' | 'remove-track' | 'reorder';
  playlistId: string;
  name?: string;
  trackId?: string;
  index?: number;
  trackIds?: string[];
};

/**
 * Playlist mutations go through the online command first; when the backend
 * rejects (offline) they are persisted to the durable outbox
 * (`offline_mutations`) together with the local library change, so they
 * survive restart. Flush + conflict detection live in offline-outbox; this
 * module maps UI ops to that envelope.
 *
 * - FIFO replay order is preserved by `created_at` in the outbox.
 * - The op carries the persisted server-observed baseline (session map as
 *   fallback) so flush can detect a server-side change while offline.
 * - Ceiling: no snapshot at all ⇒ remove/rename/reorder replay best-effort;
 *   adds are checked at flush (layer 2).
 */

async function runOp(op: PlaylistOp): Promise<void> {
  switch (op.kind) {
    case 'create':
      await invoke('create_playlist', { name: op.name });
      break;
    case 'rename':
      await invoke('rename_playlist', { playlistId: op.playlistId, name: op.name });
      break;
    case 'delete':
      await invoke('delete_playlist', { playlistId: op.playlistId });
      break;
    case 'add-track':
      await invoke('add_track_to_playlist', {
        playlistId: op.playlistId,
        trackId: op.trackId,
      });
      break;
    case 'remove-track':
      await invoke('remove_track_from_playlist', {
        playlistId: op.playlistId,
        index: op.index,
      });
      break;
    case 'reorder':
      await invoke('reorder_playlist', {
        playlistId: op.playlistId,
        trackIds: op.trackIds,
      });
      break;
  }
}

/** Record the expected post-op server state so later conflict checks pass. */
async function applySnapshot(op: PlaylistOp): Promise<void> {
  if (op.kind === 'delete') {
    deletePlaylistSnapshot(op.playlistId);
    return; // the command already cleared the persisted copy
  }
  const snap = await resolvePlaylistSnapshot(op.playlistId);
  if (!snap) return;
  let next: string[];
  switch (op.kind) {
    case 'add-track':
      next = [...snap];
      if (op.trackId && !next.includes(op.trackId)) next.push(op.trackId);
      break;
    case 'remove-track':
      if (op.index === undefined || op.index < 0 || op.index >= snap.length) return;
      next = [...snap];
      next.splice(op.index, 1);
      break;
    case 'reorder':
      if (!op.trackIds) return;
      next = op.trackIds;
      break;
    default:
      return;
  }
  setPlaylistSnapshot(op.playlistId, next);
  await savePlaylistSnapshot(op.playlistId, next);
}

/** Map a UI mutation to the durable outbox envelope. */
async function toEnvelope(op: PlaylistOp): Promise<{
  entityType: string;
  entityId: string;
  opType: string;
  payload: string;
}> {
  const base = op.kind === 'create' ? undefined : await resolvePlaylistSnapshot(op.playlistId);
  const withSnapshot = (args: object): string =>
    JSON.stringify(base ? { ...args, baseTrackIds: base } : args);
  switch (op.kind) {
    case 'create':
      return {
        entityType: 'playlist_create',
        entityId: '',
        opType: 'create',
        payload: JSON.stringify({ name: op.name ?? '' }),
      };
    case 'rename':
      return {
        entityType: 'playlist_update',
        entityId: op.playlistId,
        opType: 'rename',
        payload: withSnapshot({ name: op.name ?? '' }),
      };
    case 'delete':
      return {
        entityType: 'playlist_delete',
        entityId: op.playlistId,
        opType: 'delete',
        payload: withSnapshot({}),
      };
    case 'add-track':
      return {
        entityType: 'playlist_add_tracks',
        entityId: op.playlistId,
        opType: 'add',
        payload: withSnapshot({ trackIds: [op.trackId ?? ''] }),
      };
    case 'remove-track':
      return {
        entityType: 'playlist_remove_tracks',
        entityId: op.playlistId,
        opType: 'remove',
        payload: withSnapshot({ indexes: [op.index ?? 0] }),
      };
    case 'reorder':
      return {
        entityType: 'playlist_reorder_tracks',
        entityId: op.playlistId,
        opType: 'reorder',
        payload: withSnapshot({ trackIds: op.trackIds ?? [] }),
      };
  }
}

/**
 * Run a playlist mutation now; on failure persist it to the durable outbox.
 * Returns true when the server confirmed it, false when it was queued
 * (callers should show "queued" instead of a success message).
 */
export async function runPlaylistMutation(op: PlaylistOp): Promise<boolean> {
  try {
    await runOp(op);
  } catch {
    try {
      await enqueueMutation(await toEnvelope(op));
      toast.showToast({
        type: 'info',
        title: 'Offline',
        message: 'Playlist change queued — will sync when reconnected.',
      });
    } catch (e) {
      console.error('[outbox] failed to enqueue playlist mutation', sanitizeErrorMessage(e));
      toast.showToast({
        type: 'error',
        title: 'Offline',
        message: 'Could not queue the change — it was not saved.',
      });
    }
    return false;
  }
  // Outside the enqueue-on-failure catch on purpose: a snapshot-write failure
  // must never re-queue a mutation the server already applied.
  try {
    await applySnapshot(op);
  } catch (e) {
    console.error('[outbox] failed to persist playlist snapshot', sanitizeErrorMessage(e));
  }
  // Connection is back — drain anything queued behind this op.
  void flushOfflineMutations();
  return true;
}
