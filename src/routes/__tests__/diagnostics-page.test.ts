// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, fireEvent, waitFor } from '@testing-library/svelte';

const { mockInvoke } = vi.hoisted(() => ({ mockInvoke: vi.fn() }));

vi.mock('@tauri-apps/api/core', () => ({ invoke: mockInvoke }));
vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('$app/stores', () => ({
  page: {
    subscribe(run: (value: unknown) => void) {
      run({ url: new URL('http://localhost/diagnostics'), params: {} });
      return () => {};
    },
  },
}));
vi.mock('$lib/stores/player.svelte', () => ({
  player: {
    currentTrack: null,
    isPlaying: false,
    volume: 1,
    playTrack: vi.fn(),
    addToQueue: vi.fn(),
    togglePlay: vi.fn(),
    playNext: vi.fn(),
    playPrevious: vi.fn(),
    toggleShuffle: vi.fn(),
    toggleRepeat: vi.fn(),
    setVolume: vi.fn(),
    clearQueue: vi.fn(),
  },
}));
vi.mock('$lib/services/sync', () => ({ runSync: vi.fn(), runFullSync: vi.fn() }));
vi.mock('$lib/stores/sync-progress.svelte', () => ({ syncProgress: { isSyncing: false } }));
vi.mock('$lib/stores/toast.svelte', () => ({ toast: { showToast: vi.fn() } }));

import DiagnosticsPage from '../diagnostics/+page.svelte';
import {
  markInteractive,
  recordIpc,
  recordSearchLocal,
  recordSyncAlbumsPerMin,
  resetMetrics,
  APP_VERSION,
} from '$lib/services/metrics';
import { installGlobalErrorHandlers, getErrorLog } from '$lib/services/errorLog';

/** Value cell for a metric row (the `<dd data-metric="…">`). */
function metricValue(label: string): string {
  const cell = document.querySelector(`[data-metric="${label}"]`);
  return cell?.textContent?.trim() ?? '';
}

beforeEach(() => {
  vi.clearAllMocks();
  resetMetrics();
  mockInvoke.mockResolvedValue(0);
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe('Diagnostics panel (ticket 40)', () => {
  it('renders the session metrics with the recorded numbers', async () => {
    recordSearchLocal(50);
    recordIpc(80);
    recordSyncAlbumsPerMin(42);
    markInteractive();

    render(DiagnosticsPage);

    await waitFor(() => expect(metricValue('Search (local) p95')).toBe('50 ms'));
    expect(metricValue('IPC p95 (discovery commands)')).toBe('80 ms');
    expect(metricValue('Sync throughput')).toBe('42.0 albums/min');
    expect(metricValue('Cold start → interactive')).toMatch(/^\d+ ms$/);
    expect(metricValue('Playback failures')).toBe('0');
    // No sampler window has closed yet, and no device-open failure: both are
    // honest "—"/"0", never a fabricated number.
    expect(metricValue('Frame rate (worst 0.5 s)')).toBe('—');
    expect(metricValue('Engine start failures')).toBe('0');
    // Identity line: this build, this session, and the local-only promise.
    expect(screen.getByText(new RegExp(`v${APP_VERSION}`))).toBeInTheDocument();
    expect(screen.getByText(/stays on this device/)).toBeInTheDocument();
  });

  it('reads the backend panic count, process RSS and EQ CPU once each, and shows them', async () => {
    mockInvoke.mockResolvedValue(7);
    render(DiagnosticsPage);
    await waitFor(() => expect(metricValue('Backend panics')).toBe('7'));
    expect(mockInvoke).toHaveBeenCalledWith('get_panic_count');
    expect(mockInvoke).toHaveBeenCalledWith('get_process_rss_mb');
    expect(mockInvoke).toHaveBeenCalledWith('get_eq_cpu_pct');
    expect(mockInvoke).toHaveBeenCalledTimes(3);
    await waitFor(() => expect(metricValue('Resident memory')).toBe('7 MiB'));
    await waitFor(() => expect(metricValue('EQ CPU (10-band)')).toBe('7.00%'));

    cleanup();
    mockInvoke.mockRejectedValueOnce(new Error('no backend'));
    render(DiagnosticsPage);
    await waitFor(() => expect(metricValue('Backend panics')).toBe('—'));
  });

  // Declared before the dispatching test below: the webview error ring is
  // module state, so the "none recorded" assertion must run while empty.
  it('offers the friendly empty state when nothing failed this session', () => {
    render(DiagnosticsPage);
    expect(screen.getByText('No errors recorded')).toBeInTheDocument();
  });

  it('lists sanitized webview failures from the error log', async () => {
    expect(getErrorLog()).toHaveLength(0);
    installGlobalErrorHandlers();
    window.dispatchEvent(new ErrorEvent('error', { message: 'boom' }));
    expect(getErrorLog()).toHaveLength(1);

    render(DiagnosticsPage);
    expect(await screen.findByText('boom')).toBeInTheDocument();
    expect(screen.queryByText('No errors recorded')).not.toBeInTheDocument();
  });

  it('exports a local JSON report through a Blob download', async () => {
    const createObjectURL = vi.fn(() => 'blob:diag');
    vi.stubGlobal('URL', { ...URL, createObjectURL, revokeObjectURL: vi.fn() });
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});

    render(DiagnosticsPage);
    await fireEvent.click(screen.getByRole('button', { name: /Export diagnostics report/ }));

    expect(createObjectURL).toHaveBeenCalledTimes(1);
    expect(click).toHaveBeenCalledTimes(1);
    const blob = createObjectURL.mock.calls[0]![0] as Blob;
    const parsed = JSON.parse(await blob.text()) as { app: { version: string } };
    expect(parsed.app.version).toBe(APP_VERSION);
    expect(await screen.findByText(/nothing was sent anywhere/)).toBeInTheDocument();
  });
});
