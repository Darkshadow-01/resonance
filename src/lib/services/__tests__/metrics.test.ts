// @vitest-environment jsdom
import { describe, it, expect, beforeEach, vi, afterEach } from 'vitest';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import {
  APP_VERSION,
  RING_SIZE,
  buildDiagnosticsReport,
  downloadDiagnosticsReport,
  markInteractive,
  markFirstPaint,
  metricsSnapshot,
  p95,
  recordIpc,
  recordPlaybackError,
  recordQueueRestore,
  recordSearchLocal,
  recordStreamStart,
  recordSyncAlbumsPerMin,
  resetMetrics,
  sampleScrollActivity,
  startFrameSampler,
  stopFrameSampler,
  syncAlbumsPerMin,
  type DiagnosticsReport,
} from '../metrics';

beforeEach(() => {
  resetMetrics();
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe('p95 (pure nearest-rank)', () => {
  it('is null for no samples and the sample itself for one', () => {
    expect(p95([])).toBeNull();
    expect(p95([42])).toBe(42);
  });

  it('is order-independent and picks the 95th of 100', () => {
    const ascending = Array.from({ length: 100 }, (_, i) => i + 1); // 1..100
    expect(p95(ascending)).toBe(95);
    expect(p95([...ascending].reverse())).toBe(95);
  });

  it('rounds the rank up, so 10 samples give the 10th (largest) value', () => {
    expect(p95([5, 1, 9, 3, 7, 2, 8, 4, 6, 10])).toBe(10);
  });
});

describe('syncAlbumsPerMin (pure)', () => {
  it('is albums over minutes', () => {
    expect(syncAlbumsPerMin(60, 60_000)).toBe(60);
    expect(syncAlbumsPerMin(10, 30_000)).toBe(20);
  });

  it('is null when either input says nothing', () => {
    expect(syncAlbumsPerMin(0, 60_000)).toBeNull();
    expect(syncAlbumsPerMin(10, 0)).toBeNull();
    expect(syncAlbumsPerMin(10, -5)).toBeNull();
  });
});

describe('first paint and stream start (ticket 40)', () => {
  it('records first paint once and never rewrites it', () => {
    markFirstPaint();
    const first = metricsSnapshot().firstPaintMs;
    expect(first).not.toBeNull();
    markFirstPaint();
    expect(metricsSnapshot().firstPaintMs).toBe(first);
  });

  it('keeps stream-start samples in a bounded ring', () => {
    for (let i = 0; i < RING_SIZE + 5; i++) recordStreamStart(i);
    expect(metricsSnapshot().streamStartMs).toHaveLength(RING_SIZE);
  });

  it('surfaces stream-start p95 in the export report', () => {
    recordStreamStart(10);
    recordStreamStart(20);
    expect(buildDiagnosticsReport().p95.streamStartMs).toBe(20);
  });

  it('reset clears first paint and the stream-start ring', () => {
    markFirstPaint();
    recordStreamStart(5);
    resetMetrics();
    expect(metricsSnapshot().firstPaintMs).toBeNull();
    expect(metricsSnapshot().streamStartMs).toEqual([]);
  });
});

describe('frame sampler (library.scroll_fps, in-app half)', () => {
  it('is a no-op where requestAnimationFrame is absent, and stops cleanly', () => {
    // The node/jsdom test env used by some suites has no rAF; the sampler must
    // degrade to an inert stop function rather than throwing.
    const stop = startFrameSampler();
    expect(() => stop()).not.toThrow();
    stopFrameSampler(); // idempotent
    expect(metricsSnapshot().frameFps).toEqual([]);
  });

  it('folds a 500 ms window into a bounded FPS ring', () => {
    // Drive rAF and the clock by hand so the window boundary is deterministic.
    let cb: (() => void) | null = null;
    let t = 0;
    vi.stubGlobal('requestAnimationFrame', (fn: () => void) => {
      cb = fn;
      return 1;
    });
    vi.stubGlobal('cancelAnimationFrame', () => {
      cb = null;
    });
    vi.spyOn(performance, 'now').mockImplementation(() => t);
    try {
      const stop = startFrameSampler();
      const step = (advance: number) => {
        t += advance;
        const run = cb;
        cb = null;
        run?.();
      };
      // Two frames inside the window, then a third past the boundary: the
      // first window closes and pushes one sample.
      step(0);
      step(10);
      step(600);
      expect(metricsSnapshot().frameFps).toHaveLength(1);
      // Keep it bounded.
      for (let i = 0; i < RING_SIZE + 3; i++) step(600);
      expect(metricsSnapshot().frameFps.length).toBeLessThanOrEqual(RING_SIZE);
      stop();
    } finally {
      stopFrameSampler();
      vi.restoreAllMocks();
      vi.unstubAllGlobals();
    }
  });

  it('keeps sampling while another consumer still holds it', () => {
    let cancelled = 0;
    vi.stubGlobal('requestAnimationFrame', () => 1);
    vi.stubGlobal('cancelAnimationFrame', () => {
      cancelled += 1;
    });
    try {
      const stopA = startFrameSampler();
      const stopB = startFrameSampler();
      stopA();
      expect(cancelled).toBe(0);
      stopB();
      expect(cancelled).toBe(1);
    } finally {
      stopFrameSampler();
      vi.unstubAllGlobals();
    }
  });

  it('samples scroll activity and releases after the quiet window', () => {
    vi.useFakeTimers();
    let cancelled = 0;
    vi.stubGlobal('requestAnimationFrame', () => 1);
    vi.stubGlobal('cancelAnimationFrame', () => {
      cancelled += 1;
    });
    try {
      sampleScrollActivity();
      expect(cancelled).toBe(0);
      vi.advanceTimersByTime(1000);
      expect(cancelled).toBe(1);
    } finally {
      stopFrameSampler();
      vi.useRealTimers();
      vi.unstubAllGlobals();
    }
  });
});

describe('diagnostics report carries the environment-bound numbers', () => {
  it('includes rssMb and eqCpuPct when read, null otherwise', () => {
    const report = buildDiagnosticsReport();
    expect(report.rssMb).toBeNull();
    expect(report.eqCpuPct).toBeNull();
    expect(buildDiagnosticsReport({ rssMb: 512, eqCpuPct: 0.42 }).rssMb).toBe(512);
    expect(buildDiagnosticsReport({ rssMb: 512, eqCpuPct: 0.42 }).eqCpuPct).toBe(0.42);
  });
});

describe('bounded rings', () => {
  it(`keeps at most ${RING_SIZE} samples, dropping the oldest`, () => {
    for (let i = 1; i <= RING_SIZE + 25; i++) recordSearchLocal(i);
    const { searchLocalMs } = metricsSnapshot();
    expect(searchLocalMs).toHaveLength(RING_SIZE);
    // Oldest 25 gone, newest kept in order.
    expect(searchLocalMs[0]).toBe(26);
    expect(searchLocalMs.at(-1)).toBe(RING_SIZE + 25);
  });

  it('resets every ring and counter', () => {
    recordIpc(10);
    recordQueueRestore(20);
    recordPlaybackError('decode');
    recordSyncAlbumsPerMin(42);
    markInteractive();
    expect(metricsSnapshot().ipcMs).toHaveLength(1);

    resetMetrics();
    const snap = metricsSnapshot();
    expect(snap.searchLocalMs).toEqual([]);
    expect(snap.ipcMs).toEqual([]);
    expect(snap.queueRestoreMs).toEqual([]);
    expect(snap.syncAlbumsPerMin).toEqual([]);
    expect(snap.playbackErrorsTotal).toBe(0);
    expect(snap.playbackErrorsByCause).toEqual({});
    expect(snap.coldStartMs).toBeNull();
  });

  it('snapshots are copies — mutating a snapshot cannot poison the rings', () => {
    recordIpc(10);
    metricsSnapshot().ipcMs.push(999);
    expect(metricsSnapshot().ipcMs).toEqual([10]);
  });
});

describe('recorders', () => {
  it('counts playback failures by cause and in total', () => {
    recordPlaybackError('decode');
    recordPlaybackError('decode');
    recordPlaybackError('network');
    const snap = metricsSnapshot();
    expect(snap.playbackErrorsTotal).toBe(3);
    expect(snap.playbackErrorsByCause).toEqual({ decode: 2, network: 1 });
  });

  it('cold start is null until marked, then a non-negative number', () => {
    expect(metricsSnapshot().coldStartMs).toBeNull();
    markInteractive();
    const value = metricsSnapshot().coldStartMs;
    expect(value).not.toBeNull();
    expect(value!).toBeGreaterThanOrEqual(0);
    // First call wins — a later mark must not rewrite the number.
    const first = value;
    markInteractive();
    expect(metricsSnapshot().coldStartMs).toBe(first!);
  });
});

describe('buildDiagnosticsReport', () => {
  it('carries app identity, p95 summaries and defaults for optional inputs', () => {
    recordSearchLocal(5);
    recordIpc(7);
    recordQueueRestore(9);
    const report = buildDiagnosticsReport();

    expect(report.app.version).toBe(APP_VERSION);
    expect(Number.isNaN(Date.parse(report.generatedAt))).toBe(false);
    expect(report.p95.searchLocalMs).toBe(5);
    expect(report.p95.ipcMs).toBe(7);
    expect(report.p95.queueRestoreMs).toBe(9);
    expect(report.panicCount).toBeNull();
    expect(report.recentErrors).toEqual([]);
  });

  it('passes through the panic count and the error log it is handed', () => {
    const recentErrors = [{ time: 1, kind: 'error' as const, message: 'sanitized' }];
    const report = buildDiagnosticsReport({ panicCount: 3, recentErrors });
    expect(report.panicCount).toBe(3);
    expect(report.recentErrors).toEqual(recentErrors);
    // The input array is referenced, not re-validated: this function is pure.
    expect(recentErrors).toEqual([{ time: 1, kind: 'error', message: 'sanitized' }]);
  });
});

describe('downloadDiagnosticsReport', () => {
  it('saves pretty JSON through a Blob download — no network involved', async () => {
    const createObjectURL = vi.fn(() => 'blob:report');
    const revokeObjectURL = vi.fn();
    vi.stubGlobal('URL', { ...URL, createObjectURL, revokeObjectURL });
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});

    const report = buildDiagnosticsReport({ panicCount: 1 });
    downloadDiagnosticsReport(report);

    expect(createObjectURL).toHaveBeenCalledTimes(1);
    const blob = createObjectURL.mock.calls[0]![0] as Blob;
    expect(blob.type).toBe('application/json');
    const parsed = JSON.parse(await blob.text()) as DiagnosticsReport;
    expect(parsed.app.version).toBe(APP_VERSION);
    expect(parsed.panicCount).toBe(1);

    expect(click).toHaveBeenCalledTimes(1);
    // Revocation is deferred one tick (some browsers cancel in-flight
    // downloads when the object URL dies with the click).
    await new Promise((resolve) => setTimeout(resolve, 5));
    expect(revokeObjectURL).toHaveBeenCalledWith('blob:report');
  });
});

describe('zero network egress (ticket 40)', () => {
  const files = [
    'src/lib/services/metrics.ts',
    'src/routes/diagnostics/+page.svelte',
    'src/lib/services/errorLog.ts',
  ];

  it('never reaches for the network — only local state and one local IPC', () => {
    const forbidden = [
      /\bfetch\s*\(/,
      /XMLHttpRequest/,
      /sendBeacon/,
      /new\s+WebSocket/,
      /EventSource/,
      /importScripts/,
    ];
    for (const file of files) {
      const source = readFileSync(join(process.cwd(), file), 'utf8');
      for (const pattern of forbidden) {
        expect(source, `${file} must not use ${pattern}`).not.toMatch(pattern);
      }
    }
    // metrics.ts is the pure core: no IPC at all, by design.
    const metrics = readFileSync(join(process.cwd(), 'src/lib/services/metrics.ts'), 'utf8');
    expect(metrics).not.toMatch(/\binvoke\s*[<(]/);
  });
});
