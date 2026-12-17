import type { ErrorLogEntry } from './errorLog';
import pkg from '../../../package.json';

/**
 * Ticket 40 — local-only metrics + diagnostics export.
 *
 * Every number here is produced and kept **inside this process**: bounded
 * in-memory rings, no storage, no telemetry. This module deliberately has no
 * runtime dependency on the network — there is no `fetch`, no XHR and no
 * `invoke` in this file. The local IPC reads the diagnostics surface performs
 * (`get_panic_count`, `get_process_rss_mb`, `get_eq_cpu_pct`) live in the
 * diagnostics route, which documents them.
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
 * | library first paint     | {@link markFirstPaint}: the library route's first albums page       |
 * |                         | resolving (bootstrap → content).                                    |
 * | stream start            | {@link recordStreamStart}: armed when a source is set, recorded on  |
 * |                         | the first `onPlay` for that source (press → first audible sample).  |
 * | frame rate              | {@link startFrameSampler}/{@link sampleScrollActivity}: rAF sampler |
 * |                         | while scrolling or while diagnostics is open; each sample is a      |
 * |                         | 500 ms window's FPS (the in-app half of `library.scroll_fps`).      |
 * | resident memory         | Read (once) by the diagnostics panel via `get_process_rss_mb`; not  |
 * |                         | stored here — the panel passes it into the report.                  |
 * | eq CPU                  | Read (once) by the diagnostics panel via `get_eq_cpu_pct`; not      |
 * |                         | stored here — the panel passes it into the report.                  |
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
const streamStartRing = new Ring();
const frameRing = new Ring();

/** Playback failures by classification cause (see `playback_errors.ts`). */
const playbackErrorsByCause = new Map<string, number>();
let playbackErrorsTotal = 0;

/** App bootstrap: the moment this module was first evaluated. */
const bootstrapAt = now();
let coldStartMs: number | null = null;
let firstPaintMs: number | null = null;

/**
 * Mark "the app is interactive". Called once by the root layout's `onMount`;
 * the first call wins (a remount/HMR must not rewrite the cold-start number).
 */
export function markInteractive(): void {
  if (coldStartMs !== null) return;
  coldStartMs = Math.round(now() - bootstrapAt);
}

/**
 * Mark "the library view has painted". Called by the library route after its
 * first albums page resolves; first call wins, like {@link markInteractive}, so
 * a later sort change or remount cannot rewrite the number.
 *
 * A proxy, not a real paint timestamp: the promise settling is the last frame
 * before Svelte renders the rows. That is close enough to be a regression gate
 * and honest about what it measures (see `docs/eval.md`).
 */
export function markFirstPaint(): void {
  if (firstPaintMs !== null) return;
  firstPaintMs = Math.round(now() - bootstrapAt);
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

/**
 * Press-play → first audible sample, in ms. Armed by the player when a new
 * source is set and recorded on the first `onPlay` for that source (see
 * {@link PlayerStore}). One sample per playback start; the ring keeps the last
 * {@link RING_SIZE}.
 */
export function recordStreamStart(durationMs: number): void {
  streamStartRing.push(durationMs);
}

/** How often the frame sampler folds its window into the ring. */
export const FRAME_WINDOW_MS = 500;

let frameSamplerRaf: number | null = null;
let frameSamplerFrames = 0;
let frameSamplerWindowStart = 0;
let frameSamplerOwners = 0;

/**
 * Start sampling animation frames — the in-app half of `library.scroll_fps`.
 *
 * Reference-counted because two consumers hold it: the scroll quiet-window
 * sampler ({@link sampleScrollActivity}) and the diagnostics panel while open.
 * Each sample is an instantaneous FPS over a {@link FRAME_WINDOW_MS} window; a
 * 60 Hz display over 500 ms yields ~30 frames, so the number is stable enough
 * to be a floor rather than noise.
 *
 * No-op (returns an inert stop) where `requestAnimationFrame` is absent — node
 * test runs, old runtimes.
 */
export function startFrameSampler(): () => void {
  if (typeof requestAnimationFrame !== 'function' || typeof cancelAnimationFrame !== 'function') {
    return () => {};
  }
  frameSamplerOwners += 1;
  if (frameSamplerRaf === null) {
    frameSamplerFrames = 0;
    frameSamplerWindowStart = now();
    const tick = () => {
      const t = now();
      frameSamplerFrames += 1;
      const elapsed = t - frameSamplerWindowStart;
      if (elapsed >= FRAME_WINDOW_MS) {
        frameRing.push((frameSamplerFrames * 1000) / elapsed);
        frameSamplerFrames = 0;
        frameSamplerWindowStart = t;
      }
      frameSamplerRaf = requestAnimationFrame(tick);
    };
    frameSamplerRaf = requestAnimationFrame(tick);
  }
  let released = false;
  return () => {
    if (released) return;
    released = true;
    frameSamplerOwners = Math.max(0, frameSamplerOwners - 1);
    if (frameSamplerOwners === 0) stopFrameSamplerLoop();
  };
}

function stopFrameSamplerLoop(): void {
  if (frameSamplerRaf === null) return;
  cancelAnimationFrame(frameSamplerRaf);
  frameSamplerRaf = null;
  frameSamplerFrames = 0;
}

/** Force-stop the frame sampler regardless of owners (reset/destroy). */
export function stopFrameSampler(): void {
  frameSamplerOwners = 0;
  stopFrameSamplerLoop();
}

/** How long the scroll sampler stays on after the last scroll event. */
const SCROLL_QUIET_MS = 1000;
let scrollSamplerStop: (() => void) | null = null;
let scrollQuietTimer: ReturnType<typeof setTimeout> | null = null;

/**
 * Note scroll activity so frame windows are sampled while the user actually
 * scrolls the library — then released after a quiet second, so the rAF loop
 * never runs during idle use. Called from the root layout's scroller.
 */
export function sampleScrollActivity(): void {
  if (typeof requestAnimationFrame !== 'function' || typeof cancelAnimationFrame !== 'function') {
    return;
  }
  if (scrollSamplerStop === null) scrollSamplerStop = startFrameSampler();
  if (scrollQuietTimer !== null) clearTimeout(scrollQuietTimer);
  scrollQuietTimer = setTimeout(() => {
    scrollQuietTimer = null;
    scrollSamplerStop?.();
    scrollSamplerStop = null;
  }, SCROLL_QUIET_MS);
}

function stopScrollSampling(): void {
  if (scrollQuietTimer !== null) {
    clearTimeout(scrollQuietTimer);
    scrollQuietTimer = null;
  }
  scrollSamplerStop?.();
  scrollSamplerStop = null;
}

export function recordPlaybackError(cause: string): void {
  playbackErrorsTotal += 1;
  playbackErrorsByCause.set(cause, (playbackErrorsByCause.get(cause) ?? 0) + 1);
}

export function recordSyncAlbumsPerMin(albumsPerMin: number): void {
  syncAlbumsPerMinRing.push(albumsPerMin);
}

/**
 * How many times the native engine refused to start on this machine (device
 * could not be opened). The layout falls back to the browser player when this
 * happens, which is the *worst* playback path (whole-body buffered) — so the
 * count is the one number that says whether that fallback is dead code or a
 * daily reality. Surfaced in diagnostics; never sent anywhere.
 */
let engineStartFailures = 0;
export function recordEngineStartFailure(): void {
  engineStartFailures += 1;
}

/** albums ÷ minutes, or `null` when either input says nothing (0/≤0). */
export function syncAlbumsPerMin(albums: number, durationMs: number): number | null {
  if (albums <= 0 || durationMs <= 0) return null;
  return albums / (durationMs / 60_000);
}

/** Everything the panel renders — raw samples stay bounded (≤ RING_SIZE). */
export interface MetricsSnapshot {
  coldStartMs: number | null;
  firstPaintMs: number | null;
  searchLocalMs: number[];
  ipcMs: number[];
  queueRestoreMs: number[];
  streamStartMs: number[];
  syncAlbumsPerMin: number[];
  /** FPS samples from {@link startFrameSampler} (only while diagnostics was open). */
  frameFps: number[];
  playbackErrorsTotal: number;
  playbackErrorsByCause: Record<string, number>;
  /** Times the native engine could not open a device this session (see below). */
  engineStartFailures: number;
}

export function metricsSnapshot(): MetricsSnapshot {
  return {
    coldStartMs,
    firstPaintMs,
    searchLocalMs: searchLocalRing.values(),
    ipcMs: ipcRing.values(),
    queueRestoreMs: queueRestoreRing.values(),
    streamStartMs: streamStartRing.values(),
    syncAlbumsPerMin: syncAlbumsPerMinRing.values(),
    frameFps: frameRing.values(),
    playbackErrorsTotal,
    playbackErrorsByCause: Object.fromEntries(playbackErrorsByCause),
    engineStartFailures,
  };
}

/** Test hook: back to a fresh session (rings, counters, cold start). */
export function resetMetrics(): void {
  searchLocalRing.reset();
  ipcRing.reset();
  queueRestoreRing.reset();
  streamStartRing.reset();
  syncAlbumsPerMinRing.reset();
  frameRing.reset();
  stopScrollSampling();
  stopFrameSampler();
  playbackErrorsByCause.clear();
  playbackErrorsTotal = 0;
  engineStartFailures = 0;
  coldStartMs = null;
  firstPaintMs = null;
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
    streamStartMs: number | null;
  };
  /** Sanitized webview error log (ticket 23) — already redacted at record time. */
  recentErrors: ErrorLogEntry[];
  /** Backend panic counter (`get_panic_count`); `null` when not read. */
  panicCount: number | null;
  /**
   * Resident memory of the app process in MiB (`get_process_rss_mb`); `null`
   * when not read or unavailable (off Linux). The in-app half of `app.rss_mb`.
   */
  rssMb: number | null;
  /**
   * Realtime CPU of the 10-band EQ stage, % of one core (`get_eq_cpu_pct`);
   * `null` when not read. Same `resonance_core::perf::eq_cpu_pct` probe the
   * gated `audio.eq_cpu_pct` eval case times, run on the user's machine.
   */
  eqCpuPct: number | null;
}

/**
 * Assemble the export payload. Pure and synchronous: every input is handed in
 * by the caller (the panel), so this function does no IPC and no I/O — which
 * is exactly what the "zero network egress" test asserts.
 */
export function buildDiagnosticsReport(
  input: {
    panicCount?: number | null;
    recentErrors?: ErrorLogEntry[];
    rssMb?: number | null;
    eqCpuPct?: number | null;
  } = {},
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
      streamStartMs: p95(snapshot.streamStartMs),
    },
    recentErrors: input.recentErrors ?? [],
    panicCount: input.panicCount ?? null,
    rssMb: input.rssMb ?? null,
    eqCpuPct: input.eqCpuPct ?? null,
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
