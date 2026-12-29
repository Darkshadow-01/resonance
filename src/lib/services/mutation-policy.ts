import { toast } from '$lib/stores/toast.svelte';
import { connectivity } from '$lib/stores/connectivity.svelte';
import { sanitizeErrorMessage } from '$lib/utils/redact';

/**
 * Online-first / offline-fallback shell policy for user mutations.
 *
 * `online` runs the server command. Any rejection — currently the same shape
 * for transport and server-side errors — takes the offline path: `onOffline`
 * persists the mutation to the durable outbox while callers keep whatever
 * optimistic state they already applied. Durable rows and local writes stay
 * in the Rust core (ADR-0004).
 *
 * `onOnline` runs only after the server confirmed, so its failure can never
 * re-queue a mutation the server already applied. `announce` opts into the
 * shared offline toast wording.
 */
export type MutationOutcome<T> = { status: 'online'; value: T } | { status: 'offline' };

export async function runMutation<T>({
  online,
  onOffline,
  onOnline,
  announce,
}: {
  online: () => Promise<T>;
  onOffline: () => Promise<void> | void;
  onOnline?: (value: T) => Promise<void> | void;
  /** Name of the thing being queued, e.g. "Playlist change". */
  announce?: string;
}): Promise<MutationOutcome<T>> {
  let value: T;
  try {
    if (!connectivity.online) throw new Error('offline');
    value = await online();
  } catch {
    try {
      await onOffline();
      if (announce) {
        toast.showToast({
          type: 'info',
          title: 'Offline',
          message: `${announce} queued — will sync when reconnected.`,
        });
      }
    } catch (e) {
      console.error('[outbox] failed to queue offline mutation', sanitizeErrorMessage(e));
      if (announce) {
        toast.showToast({
          type: 'error',
          title: 'Offline',
          message: 'Could not queue the change — it was not saved.',
        });
      }
    }
    return { status: 'offline' };
  }

  if (onOnline) {
    try {
      await onOnline(value);
    } catch (e) {
      console.error('[outbox] post-online step failed', sanitizeErrorMessage(e));
    }
  }
  return { status: 'online', value };
}
