import { enqueueMutation } from './offline-outbox';
import { sanitizeErrorMessage } from '$lib/utils/redact';

export type StarOp = {
  id: string;
  type: 'track' | 'album' | 'artist';
  star: boolean;
};

const STAR_ENTITY: Record<StarOp['type'], string> = {
  track: 'star_song',
  album: 'star_album',
  artist: 'star_artist',
};

/**
 * Durable offline queue for star/unstar toggles.
 *
 * The backend already applied nothing when the server call failed, so this
 * persists the mutation to `offline_mutations` AND the local starred flag in
 * one transaction — the toggle survives restart. Flush (offline-outbox)
 * replays the server call; rows are cleared on server switch/logout/wipe.
 * If enqueue itself fails the optimistic UI state still shows the toggle and
 * `refreshStarred()` reconciles after the next sync.
 */
export async function enqueueStar(op: StarOp): Promise<void> {
  try {
    await enqueueMutation({
      entityType: STAR_ENTITY[op.type],
      entityId: op.id,
      opType: op.star ? 'star' : 'unstar',
      payload: '{}',
    });
  } catch (e) {
    console.error('[outbox] failed to enqueue star mutation', sanitizeErrorMessage(e));
  }
}
