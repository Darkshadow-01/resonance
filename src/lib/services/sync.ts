import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { auth } from '$lib/stores/auth.svelte';
import { connectivity } from '$lib/stores/connectivity.svelte';
import { toast } from '$lib/stores/toast.svelte';
import { syncProgress } from '$lib/stores/sync-progress.svelte';
import { sanitizeErrorMessage } from '$lib/utils/redact';
import { reconcilePlayStats } from './play_stats';
import { recordSyncAlbumsPerMin, syncAlbumsPerMin } from './metrics';

/** Mirrors `SyncPhase` in `src-tauri/src/sync_engine.rs` — change both together. */
export type SyncProgressPhase =
  'artists' | 'albums' | 'tracks' | 'finalizing' | 'complete' | 'error';

/**
 * Structured payload of the `sync-progress` event emitted by the sync
 * commands (`run_delta_sync` and `start_sync`).
 * Mirrors `SyncProgressEvent` in `src-tauri/src/sync_engine.rs` — the Rust
 * struct is the authoritative definition; change both in the same change set.
 *
 * `completed`/`total` are numeric counts for the *active* `phase`. `total` is
 * 0 only while a total is genuinely unknown, and each phase closes with
 * `completed === total`. `complete`/`error` are terminal (1/1 and last-known
 * counts respectively).
 */
export interface SyncProgressEvent {
  phase: SyncProgressPhase;
  completed: number;
  total: number;
  /** Short human-readable label; optional so the UI can derive its own copy. */
  message?: string;
}

/** Subscribe to sync progress events; resolves to the unlisten function. */
export function onSyncProgress(
  callback: (progress: SyncProgressEvent) => void,
): Promise<() => void> {
  return listen<SyncProgressEvent>('sync-progress', (event) => {
    callback(event.payload);
  });
}

/**
 * Ticket 40 — albums/min sampling state for the *current* run. Module-local
 * (one sync at a time, exactly like the progress store): the first `albums`
 * event opens the clock, the next non-`albums` phase closes it and records a
 * rate. Terminal `complete`/`error` events therefore also close a still-open
 * window — a failed sync still produced throughput for the albums it did.
 */
let albumsPhaseStartedAt: number | null = null;
let albumsProcessed = 0;

/**
 * Route a `sync-progress` payload into the progress store — the single
 * listener-side entry point used by `+layout.svelte`.
 *
 * Terminal phases (`complete`/`error`) are deliberately dropped here: `runSync`
 * owns completion (`completeSync`/`failSync`) when the `start_sync` invoke
 * settles, so reacting to them in the listener would fire completion twice.
 * The `message` field is not forwarded either — it may carry a raw backend
 * diagnostic (the `error` phase carries the failure string), so the UI derives
 * its own user-facing copy from `phase` instead.
 */
export function applySyncProgress(progress: SyncProgressEvent): void {
  // Metrics first: they must see terminal phases too (see the note above).
  if (progress.phase === 'albums') {
    if (albumsPhaseStartedAt === null) albumsPhaseStartedAt = performance.now();
    if (progress.completed > albumsProcessed) albumsProcessed = progress.completed;
  } else if (albumsPhaseStartedAt !== null) {
    const rate = syncAlbumsPerMin(albumsProcessed, performance.now() - albumsPhaseStartedAt);
    albumsPhaseStartedAt = null;
    albumsProcessed = 0;
    if (rate !== null) recordSyncAlbumsPerMin(rate);
  }

  if (progress.phase === 'complete' || progress.phase === 'error') return;
  syncProgress.updateProgress(progress.completed, progress.total, progress.phase);
}

/**
 * Cancellation payload, mirrored from `SYNC_CANCELLED` in
 * `src-tauri/src/sync_engine.rs` — change both in the same change set.
 *
 * The backend serializes the error as an object (`{ type, message }`); the
 * match is on the message text so both that shape and the `Display` string
 * ("System error: Sync cancelled") are recognized.
 */
const SYNC_CANCELLED = 'Sync cancelled';

/** True when a rejected sync was the stop the user asked for. */
function isCancellation(error: string): boolean {
  return error.includes(SYNC_CANCELLED);
}

/**
 * Invoke a sync command and normalize failure to `{ ok, error }`.
 *
 * Defaults to `run_delta_sync` — the incremental run is what "Sync" means
 * everywhere in the UI. `start_sync` is the full library resync.
 */
export async function triggerSync(
  command: 'run_delta_sync' | 'start_sync' = 'run_delta_sync',
): Promise<{ ok: boolean; error?: string }> {
  try {
    await invoke(command);
    return { ok: true };
  } catch (error: unknown) {
    // Backend diagnostics are server-influenced — redact before this string
    // reaches the progress bar, settings page, or home-page sync banner.
    return { ok: false, error: sanitizeErrorMessage(error) };
  }
}

/**
 * Stop the sync currently in flight (the Cancel button on the progress bar).
 *
 * Idempotent: cancelling with nothing running, or after the run already
 * finished, resolves without effect. The *running* invoke is what reports the
 * cancellation — see `runSync`.
 */
export async function cancelSync(): Promise<void> {
  try {
    await invoke('start_sync', { cancel: true });
  } catch {
    // Nothing to cancel, or the run settled first — both are fine.
  }
}

interface SyncOptions {
  onSuccess?: () => void | Promise<void>;
  onError?: (error: string) => void;
}

/** Incremental sync: only what changed since the last run (the default). */
export async function runSync(options: SyncOptions = {}): Promise<void> {
  await executeSync('run_delta_sync', options);
}

/**
 * Full library resync: re-reads every artist, album, and track list. Slow —
 * the settings page offers it as the secondary action behind plain `runSync`.
 */
export async function runFullSync(options: SyncOptions = {}): Promise<void> {
  await executeSync('start_sync', options);
}

async function executeSync(
  command: 'run_delta_sync' | 'start_sync',
  options: SyncOptions,
): Promise<void> {
  if (!auth.serverUrl || !auth.username || !auth.token || !auth.salt) return;
  if (!connectivity.online) {
    toast.showToast({
      type: 'info',
      title: 'Offline',
      message: 'Library sync will run when you reconnect.',
    });
    return;
  }

  syncProgress.startSync();
  try {
    const result = await triggerSync(command);
    if (result.ok) {
      syncProgress.completeSync();
      toast.showToast({
        type: 'success',
        title: 'Sync complete',
        message: 'Library updated successfully',
      });
      // Ticket 17 — end-of-sync reconciliation: merge the server's play
      // stats into local history. Fire-and-forget and internally
      // best-effort: it must never fail, delay, or toast over the sync.
      void reconcilePlayStats();
      await options.onSuccess?.();
      return;
    }

    const msg = result.error ?? 'Unknown error';
    if (isCancellation(msg)) {
      // The user stopped the run: close the bar with neither a completion
      // (nothing synced, so no toast and no "last synced" bump) nor a
      // failure (no red banner). `failSync('')` is the same no-op dismissal
      // the progress bar's own Dismiss button uses.
      syncProgress.failSync('');
      return;
    }

    syncProgress.failSync(msg);
    toast.showToast({ type: 'error', title: 'Sync failed', message: 'Unable to update library' });
    options.onError?.(msg);
  } catch (e: unknown) {
    const msg = sanitizeErrorMessage(e, 'Sync failed');
    syncProgress.failSync(msg);
    options.onError?.(msg);
  }
}
