import type { SyncProgressPhase } from '$lib/services/sync';

/**
 * Reactive state behind the library-sync progress bar.
 *
 * The counters are **phase-generic**: every phase of a sync (artists → albums
 * → tracks → finalizing) opens with its own `total`, so `processed`/`total`
 * always describe the *active* phase — they are not "albums". A `total` of 0
 * means "no work / total unknown"; the UI renders an indeterminate bar rather
 * than a `0 of 0` counter.
 *
 * `percent` is per-phase (how far the *active* phase has got). The backend
 * reports no cross-phase totals, so an "overall" bar would have to invent
 * weights it cannot know; see the class docs in the phase-2 notes.
 */
export class SyncProgressStore {
  isSyncing = $state(false);
  /** Phase the counters belong to; `null` before the first progress event. */
  phase: SyncProgressPhase | null = $state(null);
  /** Items finished in the active phase. */
  processed = $state(0);
  /** Items expected in the active phase; 0 = unknown / not applicable. */
  total = $state(0);
  /** Completion of the *active* phase, 0–100. */
  percent = $state(0);
  lastSyncedAt: number | null = $state(null);
  error: string | null = $state(null);

  startSync(total: number = 0) {
    this.isSyncing = true;
    this.phase = null;
    this.processed = 0;
    this.total = total;
    this.percent = 0;
    this.error = null;
  }

  /**
   * Apply a progress tick for the active phase.
   *
   * `total` refreshes the phase's expected count (phases carry their own
   * totals: artists → albums → tracks → finalizing); omit it to keep the
   * current one. `phase` names the phase the counts belong to; omit it to
   * keep the current one. A `total` of 0 means "unknown / no work" →
   * `percent` sits at 0 and the bar goes indeterminate instead of showing a
   * stale or `0 of 0` counter.
   *
   * Terminal phases (`complete`/`error`) are ignored here: they are owned by
   * `runSync` → `completeSync()`/`failSync()`, which settle when the
   * `start_sync` invoke resolves. Applying them from the event listener too
   * would fire completion/failure twice.
   */
  updateProgress(processed: number, total?: number, phase?: SyncProgressPhase) {
    if (!this.isSyncing) return;
    if (phase === 'complete' || phase === 'error') return;
    if (phase !== undefined) this.phase = phase;
    this.processed = processed;
    if (total !== undefined) this.total = total;
    this.percent =
      this.total > 0
        ? Math.min(100, Math.max(0, Math.round((this.processed / this.total) * 100)))
        : 0;
  }

  completeSync() {
    this.isSyncing = false;
    this.phase = 'complete';
    this.processed = this.total;
    this.percent = 100;
    this.lastSyncedAt = Date.now();
    this.error = null;
  }

  failSync(error: string) {
    this.isSyncing = false;
    this.phase = 'error';
    this.error = error;
  }
}

export const syncProgress = new SyncProgressStore();
