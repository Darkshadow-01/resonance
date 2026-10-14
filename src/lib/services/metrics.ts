import type { ErrorLogEntry } from './errorLog';
import pkg from '../../../package.json';

/**
 * Ticket 40 — local-only metrics + diagnostics export.
 *
 * Every number here is produced and kept **inside this process**: bounded
 * in-memory rings, no storage, no telemetry. This module deliberately has no
 * runtime dependency on the network — there is no `fetch`, no XHR and no
 * `invoke` in this file. The one IPC read the diagnostics surface performs
 * (`get_panic_count`) lives in the diagnostics route, which documents it.
 *
 * What is measured, and how (all timestamps come from `performance.now()`):
 *
 * | Metric                  | Measurement                                                        |
 * | ----------------------- | ------------------------------------------------------------------ |
 * | cold start → interactive | {@link markInteractive}: this module's import (app bootstrap) to  |
 * |                         | the root layout's `onMount` (first interactive shell).              |
 * | search local p95        | {@link recordSearchLocal}: timed inside `queries.searchLocal`.      |
 * | sync albums/min         | {@link recordSyncAlbumsPerMin}: derived by `sync.applySyncProgress` |
 * |                         | from the `albums` phase (first event → phase end).                  |
 * | playback errors by cause| {@link recordPlaybackError}: called from `player.handlePlaybackError` |
 * |                         | right after `classifyPlaybackError`.                                |
 * | IPC p95                 | {@link recordIpc}: a local `ipc()` helper in `discovery.ts` wraps the|
 * |                         | discovery command round-trips. One documented choke point rather    |
 * |                         | than a global probe (patching `@tauri-apps/api` was rejected as      |
 * |                         | risky) — wrap `invoke` the same way in any service to widen the      |
 * |                         | sample. This file itself performs no IPC at all.                     |
 * | queue restore latency   | {@link recordQueueRestore}: timed at the startup `restoreQueue()`   |
 * |                         | call site in `player.svelte.ts`.                                    |
 * | panic count             | Read (once) by the diagnostics panel via `get_panic_count`; not     |
 * |                         | stored here — the panel passes it into the report.                  |
 *
 * p95 is computed by the pure {@link p95} helper at read time (display/export),
 * so the rings store raw samples and remain trivially testable.
 */

/** Bounded sample count per ring — the last N samples win, forever. */
export const RING_SIZE = 100;

/** App identity for the exported report (package.json is the source of truth). */
export const APP_NAME: string = pkg.name;
export const APP_VERSION: string = pkg.version;

function now(): number {
  return typeof performance !== 'undefined' ? performance.now() : Date.now();
}

/**
 * Nearest-rank p95 over a sample list — pure, order-independent, `null` when
 * there is nothing to summarise. Rank = ceil(0.95·n), so 100 samples give the
 * 95th smallest value and a single sample gives itself.
 */
export function p95(values: readonly number[]): number | null {
  if (values.length === 0) return null;
  const sorted = [...values].sort((a, b) => a - b);
  const index = Math.ceil(0.95 * sorted.length) - 1;
  return sorted[Math.max(0, Math.min(sorted.length - 1, index))] ?? null;
}

/** Fixed-capacity FIFO of duration samples. */
class Ring {
  private samples: number[] = [];

  push(value: number): void {
    this.samples.push(value);
    if (this.samples.length > RING_SIZE) {
      this.samples.splice(0, this.samples.length - RING_SIZE);
    }
  }

  values(): number[] {
    return [...this.samples];
  }

  reset(): void {
    this.samples = [];
  }
}

const searchLocalRing = new Ring();
const ipcRing = new Ring();
const queueRestoreRing = new Ring();
const syncAlbumsPerMinRing = new Ring();

/** Playback failures by classification cause (see `playback_errors.ts`). */
const playbackErrorsByCause = new Map<string, number>();
let playbackErrorsTotal = 0;

/** App bootstrap: the moment this module was first evaluated. */
const bootstrapAt = now();
let coldStartMs: number | null = null;

/**
 * Mark "the app is interactive". Called once by the root layout's `onMount`;
 * the first call wins (a remount/HMR must not rewrite the cold-start number).
 */
export function markInteractive(): void {
  if (coldStartMs !== null) return;
  coldStartMs = Math.round(now() - bootstrapAt);
}

export function recordSearchLocal(durationMs: number): void {
  searchLocalRing.push(durationMs);
}

export function recordIpc(durationMs: number): void {
  ipcRing.push(durationMs);
}

export function recordQueueRestore(durationMs: number): void {
  queueRestoreRing.push(durationMs);
}

export function recordPlaybackError(cause: string): void {
  playbackErrorsTotal += 1;
  playbackErrorsByCause.set(cause, (playbackErrorsByCause.get(cause) ?? 0) + 1);
}

export function recordSyncAlbumsPerMin(albumsPerMin: number): void {
  syncAlbumsPerMinRing.push(albumsPerMin);
}

/** albums ÷ minutes, or `null` when either input says nothing (0/≤0). */
export function syncAlbumsPerMin(albums: number, durationMs: number): number | null {
  if (albums <= 0 || durationMs <= 0) return null;
  return albums / (durationMs / 60_000);
}

/** Everything the panel renders — raw samples stay bounded (≤ RING_SIZE). */
export interface MetricsSnapshot {
  coldStartMs: number | null;
  searchLocalMs: number[];
  ipcMs: number[];
  queueRestoreMs: number[];
  syncAlbumsPerMin: number[];
  playbackErrorsTotal: number;
  playbackErrorsByCause: Record<string, number>;
}

export function metricsSnapshot(): MetricsSnapshot {
  return {
    coldStartMs,
    searchLocalMs: searchLocalRing.values(),
    ipcMs: ipcRing.values(),
    queueRestoreMs: queueRestoreRing.values(),
    syncAlbumsPerMin: syncAlbumsPerMinRing.values(),
    playbackErrorsTotal,
    playbackErrorsByCause: Object.fromEntries(playbackErrorsByCause),
  };
}

/** Test hook: back to a fresh session (rings, counters, cold start). */
export function resetMetrics(): void {
  searchLocalRing.reset();
  ipcRing.reset();
  queueRestoreRing.reset();
  syncAlbumsPerMinRing.reset();
  playbackErrorsByCause.clear();
  playbackErrorsTotal = 0;
  coldStartMs = null;
}

export interface DiagnosticsReport {
  generatedAt: string;
  app: { name: string; version: string };
  metrics: MetricsSnapshot;
  /** p95 of each duration ring, computed at export time. */
  p95: {
    searchLocalMs: number | null;
    ipcMs: number | null;
    queueRestoreMs: number | null;
  };
  /** Sanitized webview error log (ticket 23) — already redacted at record time. */
  recentErrors: ErrorLogEntry[];
  /** Backend panic counter (`get_panic_count`); `null` when not read. */
  panicCount: number | null;
}

/**
 * Assemble the export payload. Pure and synchronous: every input is handed in
 * by the caller (the panel), so this function does no IPC and no I/O — which
 * is exactly what the "zero network egress" test asserts.
 */
export function buildDiagnosticsReport(
  input: { panicCount?: number | null; recentErrors?: ErrorLogEntry[] } = {},
): DiagnosticsReport {
  const snapshot = metricsSnapshot();
  return {
    generatedAt: new Date().toISOString(),
    app: { name: APP_NAME, version: APP_VERSION },
    metrics: snapshot,
    p95: {
      searchLocalMs: p95(snapshot.searchLocalMs),
      ipcMs: p95(snapshot.ipcMs),
      queueRestoreMs: p95(snapshot.queueRestoreMs),
    },
    recentErrors: input.recentErrors ?? [],
    panicCount: input.panicCount ?? null,
  };
}

/**
 * Download the report as pretty-printed JSON — `Blob` + an anchor `download`
 * click, both renderer-local. No `fetch`, no server round trip.
 */
export function downloadDiagnosticsReport(report: DiagnosticsReport): void {
  const json = JSON.stringify(report, null, 2);
  const blob = new Blob([json], { type: 'application/json' });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement('a');
  anchor.href = url;
  anchor.download = `resonance-diagnostics-${report.generatedAt.replace(/[:.]/g, '-')}.json`;
  document.body.appendChild(anchor);
  anchor.click();
  anchor.remove();
  // Revoked on the next tick: some browsers cancel an in-flight download when
  // the object URL dies synchronously with the click.
  setTimeout(() => URL.revokeObjectURL(url), 0);
}
