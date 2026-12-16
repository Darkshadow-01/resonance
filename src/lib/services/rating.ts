import { invoke } from '@tauri-apps/api/core';
import { enqueueMutation } from './offline-outbox';
import { sanitizeErrorMessage } from '$lib/utils/redact';

export type RatingEntityType = 'track' | 'album';

/**
 * Mirrors `RatingOutcome` in `src-tauri/src/rating.rs` — change both together.
 *
 * - `'server'` — the server accepted the write and the local row was updated
 *   behind it; `rating` echoes the applied value (`0` = cleared).
 * - `'unsupported'` — the server lacks `setRating`. The backend wrote NOTHING
 *   locally, so the caller must not fake the star either: revert the
 *   optimistic value and hide the control for this server.
 */
export interface RatingOutcome {
  source: 'server' | 'unsupported';
  rating: number | null;
}

/** Outbox vocabulary for ratings (offline_outbox.rs `validate`). */
const RATING_ENTITY: Record<RatingEntityType, string> = {
  track: 'rating_song',
  album: 'rating_album',
};

/**
 * Server-first `setRating`. Rejects on a network/transport failure — the
 * Rust command deliberately propagates the error instead of enqueueing
 * itself ("Network errors propagate as Err so the frontend can enqueue the
 * outbox mutation instead", `rating.rs::set_rating_inner`), so that an
 * `unsupported` answer and an offline one can never be confused here.
 */
export async function setRating(
  id: string,
  entityType: RatingEntityType,
  rating: number,
): Promise<RatingOutcome> {
  return await invoke<RatingOutcome>('set_rating', { id, entityType, rating });
}

/**
 * Durable offline queue for a rating the server never saw (ticket 35).
 *
 * `enqueue_mutation` is not a bare queue row: for `rating_*` it applies the
 * local rating AND inserts the mutation in one SQLite transaction
 * (`offline_outbox.rs::apply_local_change`), so the star the user just set
 * survives a restart and is replayed by `flushOfflineMutations`. If enqueue
 * itself fails the optimistic UI still shows the chosen value and the next
 * sync reconciles it from the server.
 */
export async function enqueueRating(op: {
  id: string;
  type: RatingEntityType;
  rating: number;
}): Promise<void> {
  try {
    await enqueueMutation({
      entityType: RATING_ENTITY[op.type],
      entityId: op.id,
      opType: 'set',
      payload: JSON.stringify({ rating: op.rating }),
    });
  } catch (e) {
    console.error('[outbox] failed to enqueue rating mutation', sanitizeErrorMessage(e));
  }
}
