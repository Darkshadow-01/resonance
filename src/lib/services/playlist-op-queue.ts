import { invoke } from '@tauri-apps/api/core';
import {
  deletePlaylistSnapshot,
  enqueueMutation,
  flushOfflineMutations,
  resolvePlaylistSnapshot,
  savePlaylistSnapshot,
  setPlaylistSnapshot,
} from './offline-outbox';
import { runMutation } from './mutation-policy';

export type PlaylistOp = {
  kind: 'create' | 'rename' | 'delete' | 'add-track' | 'remove-track' | 'reorder';
  playlistId: string;
  name?: string;
  trackId?: string;
  index?: number;
  trackIds?: string[];
};

type PlaylistSpec = {
  command: (op: PlaylistOp) => { cmd: string; args: Record<string, unknown> };
  entityType: string;
  entityId: (op: PlaylistOp) => string;
  opType: string;
  /** `create` has no local playlist id yet, so it never carries a baseline. */
  needsBase: boolean;
  payload: (op: PlaylistOp) => object;
  /** `null` deletes the snapshot; `undefined` leaves it unchanged. */
  nextSnapshot?: ((snap: string[], op: PlaylistOp) => string[] | undefined) | null;
};

/** One row per op kind: online command, outbox envelope and post-op snapshot. */
const PLAYLIST_OPS: Record<PlaylistOp['kind'], PlaylistSpec> = {
  create: {
    command: (op) => ({ cmd: 'create_playlist', args: { name: op.name } }),
    entityType: 'playlist_create',
    entityId: () => '',
    opType: 'create',
    needsBase: false,
    payload: (op) => ({ name: op.name ?? '' }),
  },
  rename: {
    command: (op) => ({
      cmd: 'rename_playlist',
      args: { playlistId: op.playlistId, name: op.name },
    }),
    entityType: 'playlist_update',
    entityId: (op) => op.playlistId,
    opType: 'rename',
    needsBase: true,
    payload: (op) => ({ name: op.name ?? '' }),
  },
  delete: {
    command: (op) => ({
      cmd: 'delete_playlist',
      args: { playlistId: op.playlistId },
    }),
    entityType: 'playlist_delete',
    entityId: (op) => op.playlistId,
    opType: 'delete',
    needsBase: true,
    payload: () => ({}),
    nextSnapshot: null,
  },
  'add-track': {
    command: (op) => ({
      cmd: 'add_track_to_playlist',
      args: { playlistId: op.playlistId, trackId: op.trackId },
    }),
    entityType: 'playlist_add_tracks',
    entityId: (op) => op.playlistId,
    opType: 'add',
    needsBase: true,
    payload: (op) => ({ trackIds: [op.trackId ?? ''] }),
    nextSnapshot: (snap, op) => [
      ...snap,
      ...(op.trackId && !snap.includes(op.trackId) ? [op.trackId] : []),
    ],
  },
  'remove-track': {
    command: (op) => ({
      cmd: 'remove_track_from_playlist',
      args: { playlistId: op.playlistId, index: op.index },
    }),
    entityType: 'playlist_remove_tracks',
    entityId: (op) => op.playlistId,
    opType: 'remove',
    needsBase: true,
    payload: (op) => ({ indexes: [op.index ?? 0] }),
    nextSnapshot: (snap, op) => {
      if (op.index === undefined || op.index < 0 || op.index >= snap.length) return undefined;
      const next = [...snap];
      next.splice(op.index, 1);
      return next;
    },
  },
  reorder: {
    command: (op) => ({
      cmd: 'reorder_playlist',
      args: { playlistId: op.playlistId, trackIds: op.trackIds },
    }),
    entityType: 'playlist_reorder_tracks',
    entityId: (op) => op.playlistId,
    opType: 'reorder',
    needsBase: true,
    payload: (op) => ({ trackIds: op.trackIds ?? [] }),
    nextSnapshot: (_snap, op) => op.trackIds,
  },
};

/** Record the expected post-op server state so later conflict checks pass. */
async function applySnapshot(op: PlaylistOp, spec: PlaylistSpec): Promise<void> {
  if (spec.nextSnapshot === null) {
    deletePlaylistSnapshot(op.playlistId);
    return; // the command already cleared the persisted copy
  }
  if (!spec.nextSnapshot) return;
  const snap = await resolvePlaylistSnapshot(op.playlistId);
  if (!snap) return;
  const next = spec.nextSnapshot(snap, op);
  if (!next) return;
  setPlaylistSnapshot(op.playlistId, next);
  await savePlaylistSnapshot(op.playlistId, next);
}

/** Map a UI mutation to the durable outbox envelope. */
async function toEnvelope(op: PlaylistOp, spec: PlaylistSpec) {
  const base = spec.needsBase ? await resolvePlaylistSnapshot(op.playlistId) : undefined;
  const payload = spec.payload(op);
  return {
    entityType: spec.entityType,
    entityId: spec.entityId(op),
    opType: spec.opType,
    payload: JSON.stringify(base ? { ...payload, baseTrackIds: base } : payload),
  };
}

/**
 * Run a playlist mutation now; on failure persist it to the durable outbox.
 * Returns true when the server confirmed it, false when it was queued
 * (callers should show "queued" instead of a success message).
 */
export async function runPlaylistMutation(op: PlaylistOp): Promise<boolean> {
  const spec = PLAYLIST_OPS[op.kind];
  const outcome = await runMutation({
    online: () => {
      const { cmd, args } = spec.command(op);
      return invoke(cmd, args);
    },
    onOffline: async () => {
      await enqueueMutation(await toEnvelope(op, spec));
    },
    // Outside the enqueue-on-failure catch on purpose: a snapshot-write
    // failure must never re-queue a mutation the server already applied.
    onOnline: async () => {
      try {
        await applySnapshot(op, spec);
      } finally {
        // Connection is back — drain anything queued behind this op.
        void flushOfflineMutations();
      }
    },
    announce: 'Playlist change',
  });
  return outcome.status === 'online';
}
