<script lang="ts">
  import { syncProgress } from '$lib/stores/sync-progress.svelte';
  import { cancelSync } from '$lib/services/sync';
  import type { SyncProgressPhase } from '$lib/services/sync';
  import { sanitizeErrorMessage } from '$lib/utils/redact';

  /**
   * Ticket 05 — the display boundary for the failure line.
   *
   * Redaction first (`sync.ts` already redacts at set-time; this is the
   * idempotent second layer at the render site), then drop anything that
   * still reads backend-shaped — Rust enum paths (`AppError::…`), URLs,
   * JSON payloads, `server_msg` — so the fixed phase copy ("Sync failed")
   * stands alone rather than leaking a diagnostic. Fixed client strings
   * such as "Network error: Connection failed" pass through untouched.
   */
  function safeErrorDetail(raw: string): string | null {
    const safe = sanitizeErrorMessage(raw);
    return /\bAppError\b|\w+::|:\/\/|\bserver_msg\b|^\s*[{["]/.test(safe) ? null : safe;
  }

  const failureDetail = $derived.by(() =>
    syncProgress.error ? safeErrorDetail(syncProgress.error) : null,
  );

  /**
   * User-facing copy is derived from the *phase*, never from the event's
   * `message`: the terminal `error` message carries a raw backend diagnostic,
   * and phase-only copy keeps a single source of truth for these strings.
   * The one place the failure reason is shown (the error alert) goes through
   * `safeErrorDetail` above.
   */
  function phaseLabel(phase: SyncProgressPhase | null): string {
    switch (phase) {
      case 'artists':
        return 'Syncing artists...';
      case 'albums':
        return 'Syncing albums...';
      case 'tracks':
        return 'Syncing tracks...';
      case 'finalizing':
        return 'Finalizing your library...';
      case 'complete':
        return 'Sync complete';
      case 'error':
        return 'Sync failed';
      default:
        // Before the first event of a run — work has started, totals unknown.
        return 'Syncing library...';
    }
  }

  interface ProgressCopy {
    label: string;
    /** Right-hand status; null when there is nothing truthful to count. */
    counter: string | null;
    /** The phase's counts cannot be read as one ratio → animated bar. */
    indeterminate: boolean;
  }

  function deriveCopy(): ProgressCopy {
    const { phase, processed, total, percent } = syncProgress;
    const label = phaseLabel(phase);

    // `total === 0` means "unknown / no work" (and covers an empty library),
    // and `finalizing` multiplexes two sub-steps — playlists, then favorites —
    // whose totals restart inside the phase, so a single ratio would jump
    // backwards. Both render indeterminate instead of a `0 of 0` counter.
    if (total === 0 || phase === 'finalizing') {
      return { label, counter: null, indeterminate: true };
    }

    switch (phase) {
      case 'artists':
        return { label, counter: `${processed} of ${total} artists`, indeterminate: false };
      case 'albums':
        return { label, counter: `${processed} of ${total} albums`, indeterminate: false };
      case 'tracks':
        // The tracks phase counts *album* fetches (sync_engine.rs), so
        // "N of M tracks" would be false — and reusing the unit "albums" here
        // is exactly the stale-unit bug this copy replaced. Show a unit-free
        // percentage instead.
        return { label, counter: `${percent}%`, indeterminate: false };
      default:
        return { label, counter: null, indeterminate: false };
    }
  }

  let copy = $derived.by(deriveCopy);
</script>

{#if syncProgress.isSyncing || syncProgress.error}
  <div
    class="fixed top-0 left-0 right-0 z-40"
    style="background: var(--color-surface-1); border-bottom: var(--border-w) solid var(--border); top: env(safe-area-inset-top, 0); left: env(safe-area-inset-left, 0); right: env(safe-area-inset-right, 0);"
  >
    <div class="max-w-7xl mx-auto px-4 py-2">
      {#if syncProgress.isSyncing}
        <div class="flex items-center gap-3">
          <div class="spinner h-4 w-4" aria-hidden="true"></div>
          <div class="flex-1">
            <div class="flex justify-between text-sm mb-1">
              <span style="color: var(--text-secondary);">{copy.label}</span>
              {#if copy.counter}
                <span style="color: var(--text-tertiary);">{copy.counter}</span>
              {/if}
            </div>
            <div
              class="relative w-full rounded-full h-2 overflow-hidden"
              style="background: var(--bg-elevated);"
              role="progressbar"
              aria-valuenow={copy.indeterminate ? undefined : syncProgress.percent}
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuetext={copy.indeterminate ? undefined : (copy.counter ?? undefined)}
              aria-label="Sync progress"
            >
              {#if copy.indeterminate}
                <div class="indeterminate-block" style="background: var(--accent);"></div>
              {:else}
                <div
                  class="h-2 rounded-full transition-[width] duration-slow"
                  style="background: var(--accent); width: {syncProgress.percent}%;"
                ></div>
              {/if}
            </div>
          </div>
          <!-- Stop button: flips the in-flight run's cancel token. The bar
               itself is closed by `runSync`, which sees the running invoke
               reject with the cancellation — nothing to do here but ask. -->
          <button
            type="button"
            class="text-sm shrink-0 touch-44"
            style="color: var(--text-tertiary);"
            aria-label="Cancel sync"
            onclick={() => void cancelSync()}
          >
            Cancel
          </button>
        </div>
      {:else if syncProgress.error}
        <div class="flex items-center gap-3" style="color: var(--error-light);" role="alert">
          <span>⚠</span>
          <span class="flex-1">Sync failed{failureDetail ? `: ${failureDetail}` : ''}</span>
          <button
            onclick={() => syncProgress.failSync('')}
            class="text-sm touch-44"
            style="color: var(--error-light);"
          >
            Dismiss
          </button>
        </div>
      {/if}
    </div>
  </div>
{/if}

<style>
  /* Indeterminate state: a block sliding across the track. No numeric claim,
     so it stays honest when a total is unknown or restarts mid-phase. */
  .indeterminate-block {
    position: absolute;
    top: 0;
    bottom: 0;
    left: 0;
    width: 38%;
    border-radius: 9999px;
    animation: sync-indeterminate 1.4s ease-in-out infinite;
  }

  @keyframes sync-indeterminate {
    0% {
      transform: translateX(-100%);
    }
    100% {
      transform: translateX(300%);
    }
  }

  /* app.css zeroes animation durations globally on reduced motion; park the
     block at its starting position so the state still reads as "working". */
  @media (prefers-reduced-motion: reduce) {
    .indeterminate-block {
      animation: none;
    }
  }
</style>
