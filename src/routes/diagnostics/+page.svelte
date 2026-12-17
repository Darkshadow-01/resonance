<script lang="ts">
  /**
   * Ticket 40 — local diagnostics panel. Hidden on purpose: the only way in
   * is the command palette's "Diagnostics" command (the route itself has no
   * link in the nav shell).
   *
   * Everything rendered here is process-local: metrics rings, the sanitized
   * webview error log, and one backend panic counter read on mount. The
   * export button writes a JSON file through a Blob download — no `fetch`, no
   * upload, no telemetry. `metrics.ts` (the module behind the numbers) holds
   * the same guarantee, and `diagnostics-page.test.ts` asserts it.
   */
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import {
    APP_NAME,
    APP_VERSION,
    buildDiagnosticsReport,
    downloadDiagnosticsReport,
    metricsSnapshot,
    p95,
    startFrameSampler,
    type MetricsSnapshot,
  } from '$lib/services/metrics';
  import { getErrorLog, type ErrorLogEntry } from '$lib/services/errorLog';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';
  import CommandPalette from '$lib/components/CommandPalette/CommandPalette.svelte';
  import { handleBackClick } from '$lib/utils/navigation';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import { Activity, Download, FileWarning } from '@lucide/svelte';

  // The rings are plain module state (not reactive), so the panel reads them
  // when it opens: once immediately, then once more on the next tick — the
  // root layout records `markInteractive()` in ITS onMount during the same
  // mount pass, and parent/child onMount order is not a contract worth
  // betting the cold-start row on.
  let snapshot: MetricsSnapshot | null = $state(metricsSnapshot());
  let recentErrors: ErrorLogEntry[] = $state([]);
  /**
   * Backend panic counter — the one IPC this page makes (a local Rust
   * command, not network). `null` = not read yet or unavailable; the row
   * then says "—".
   */
  let panicCount: number | null = $state(null);
  /**
   * Resident memory in MiB (Linux `/proc/self/status`), read once on mount via
   * a local Rust command. `null` = not read yet or unavailable (off Linux).
   */
  let rssMb: number | null = $state(null);
  /**
   * Realtime CPU of the 10-band EQ stage at 48 kHz stereo, % of one core,
   * read once on mount via a local Rust command. `null` = not read yet.
   */
  let eqCpuPct: number | null = $state(null);
  let exported = $state(false);

  onMount(() => {
    const read = () => {
      snapshot = metricsSnapshot();
      recentErrors = getErrorLog();
    };
    read();
    // Frame sampling only while this panel is open: the user scrolls to
    // exercise it, and the numbers stay out of the normal playback path.
    const stopSampler = startFrameSampler();
    const samplerPoll = setInterval(read, 1000);
    void (async () => {
      try {
        panicCount = await invoke<number>('get_panic_count');
      } catch {
        panicCount = null;
      }
      try {
        rssMb = await invoke<number | null>('get_process_rss_mb');
      } catch {
        rssMb = null;
      }
      try {
        eqCpuPct = await invoke<number | null>('get_eq_cpu_pct');
      } catch {
        eqCpuPct = null;
      }
    })();
    return () => {
      clearInterval(samplerPoll);
      stopSampler();
    };
  });

  const searchP95 = $derived(snapshot ? p95(snapshot.searchLocalMs) : null);
  const ipcP95 = $derived(snapshot ? p95(snapshot.ipcMs) : null);
  const restoreP95 = $derived(snapshot ? p95(snapshot.queueRestoreMs) : null);
  const latestSyncRate = $derived(snapshot?.syncAlbumsPerMin.at(-1) ?? null);
  /** Worst 500 ms window while this panel was open — the scroll frame floor. */
  const fpsWorst = $derived(
    snapshot && snapshot.frameFps.length > 0 ? Math.min(...snapshot.frameFps) : null,
  );

  function ms(value: number | null): string {
    return value === null ? '—' : `${Math.round(value)} ms`;
  }

  function exportReport() {
    downloadDiagnosticsReport(
      buildDiagnosticsReport({
        panicCount,
        recentErrors: snapshot ? recentErrors : [],
        rssMb,
        eqCpuPct,
      }),
    );
    exported = true;
  }

  /** Display rows: [label, value, foot-note]. */
  const rows = $derived.by<Array<[string, string, string]>>(() => {
    if (!snapshot) return [];
    const causes = Object.entries(snapshot.playbackErrorsByCause);
    return [
      [
        'Cold start → interactive',
        snapshot.coldStartMs === null ? '—' : `${Math.round(snapshot.coldStartMs)} ms`,
        'App launch to first interactive shell',
      ],
      [
        'Library first paint',
        snapshot.firstPaintMs === null ? '—' : `${Math.round(snapshot.firstPaintMs)} ms`,
        'Bootstrap to first albums page resolved',
      ],
      ['Search (local) p95', ms(searchP95), `${snapshot.searchLocalMs.length} sample(s)`],
      ['IPC p95 (discovery commands)', ms(ipcP95), `${snapshot.ipcMs.length} sample(s)`],
      ['Queue restore', ms(restoreP95), `${snapshot.queueRestoreMs.length} sample(s)`],
      [
        'Sync throughput',
        latestSyncRate === null ? '—' : `${latestSyncRate.toFixed(1)} albums/min`,
        `${snapshot.syncAlbumsPerMin.length} completed phase(s)`,
      ],
      [
        'Playback failures',
        String(snapshot.playbackErrorsTotal),
        causes.length > 0
          ? causes.map(([cause, n]) => `${cause}: ${n}`).join(', ')
          : 'none recorded this session',
      ],
      [
        'Frame rate (worst 0.5 s)',
        fpsWorst === null ? '—' : `${Math.round(fpsWorst)} fps`,
        `${snapshot.frameFps.length} window(s) while scrolling or while this panel is open`,
      ],
      [
        'Resident memory',
        rssMb === null ? '—' : `${rssMb} MiB`,
        'app process RSS (Linux /proc), read once on open',
      ],
      [
        'EQ CPU (10-band)',
        eqCpuPct === null ? '—' : `${eqCpuPct.toFixed(2)}%`,
        'realtime cost at 48 kHz stereo, % of one core, measured here',
      ],
      [
        'Engine start failures',
        String(snapshot.engineStartFailures),
        'times the native engine could not open a device (browser fallback)',
      ],
      [
        'Backend panics',
        panicCount === null ? '—' : String(panicCount),
        'counted by the Rust panic hook',
      ],
    ];
  });
</script>

<svelte:head>
  <title>Diagnostics · Resonance</title>
</svelte:head>

<div class="w-full max-w-2xl mx-auto px-4 py-6 flex flex-col gap-6">
  <div class="flex items-center gap-3">
    <a
      href="/"
      class="inline-flex h-11 w-11 items-center justify-center rounded-full text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--color-surface-2)] transition-colors"
      aria-label="Back to home"
      onclick={(event) => handleBackClick(event, window.history)}
    >
      <svg
        xmlns="http://www.w3.org/2000/svg"
        width="20"
        height="20"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="2"
        stroke-linecap="round"
        stroke-linejoin="round"
        aria-hidden="true"
      >
        <path d="m12 19-7-7 7-7" /><path d="M19 12H5" />
      </svg>
    </a>
    <div class="min-w-0">
      <h1 class="text-lg font-semibold flex items-center gap-2">
        <Activity size={16} aria-hidden="true" />
        Diagnostics
      </h1>
      <p class="meta" style="color: var(--text-tertiary);">
        {APP_NAME} v{APP_VERSION} · everything here stays on this device
      </p>
    </div>
  </div>

  <section aria-label="Session metrics" class="flex flex-col gap-2">
    <h2 class="heading heading-3 heading-serif">Session metrics</h2>
    <dl class="rounded-xl overflow-hidden" style="background: var(--color-surface-2);">
      {#each rows as [label, value, note], i (label)}
        <div
          class="flex items-baseline justify-between gap-4 px-4 py-3 {i > 0 ? 'border-t' : ''}"
          style="border-color: var(--border);"
        >
          <!--
            The label and its explanatory note are one *term*, not a term plus a
            second description: a `<div>` grouping the `<dt>`/`<dd>` pair would sit
            between `<dl>` and the elements it must contain directly, which is what
            axe reports as `definition-list` + `dlitem` (the a11y gate in
            tests/e2e/a11y.spec.ts caught exactly this). The value below is the
            single description.
          -->
          <dt class="min-w-0">
            <span class="block text-sm" style="color: var(--text-primary);">{label}</span>
            <span class="block meta" style="color: var(--text-tertiary);">{note}</span>
          </dt>
          <dd
            class="font-mono-num text-sm shrink-0"
            style="color: var(--text-secondary);"
            data-metric={label}
          >
            {value}
          </dd>
        </div>
      {/each}
    </dl>
  </section>

  <section aria-label="Recent errors" class="flex flex-col gap-2">
    <h2 class="heading heading-3 heading-serif">Recent errors</h2>
    {#if recentErrors.length === 0}
      <EmptyState
        icon={FileWarning}
        title="No errors recorded"
        description="Webview failures this session show up here, already redacted."
      />
    {:else}
      <ul
        class="rounded-xl overflow-hidden"
        style="background: var(--color-surface-2);"
        role="list"
      >
        {#each recentErrors as entry, i (i)}
          <li
            class="px-4 py-3 {i > 0 ? 'border-t' : ''} flex items-baseline justify-between gap-3"
            style="border-color: var(--border);"
          >
            <span class="text-sm break-all" style="color: var(--text-primary);">
              {sanitizeErrorMessage(entry.message)}
            </span>
            <span class="meta shrink-0" style="color: var(--text-muted);">
              {entry.kind} · {new Date(entry.time).toLocaleTimeString()}
            </span>
          </li>
        {/each}
      </ul>
    {/if}
  </section>

  <section aria-label="Export" class="flex flex-col gap-3">
    <button type="button" class="btn btn-secondary touch-44 self-start" onclick={exportReport}>
      <Download size={14} aria-hidden="true" />
      Export diagnostics report
    </button>
    <p class="meta" style="color: var(--text-tertiary);">
      {exported
        ? 'Report downloaded as JSON — nothing was sent anywhere.'
        : 'A JSON snapshot of the numbers above plus the recent error log.'}
    </p>
  </section>
</div>

<CommandPalette />
