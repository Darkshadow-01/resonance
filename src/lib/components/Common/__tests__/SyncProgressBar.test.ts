// @vitest-environment jsdom
import { describe, it, expect, afterEach, beforeEach, vi } from 'vitest';
import { render, cleanup } from '@testing-library/svelte';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { tick } from 'svelte';

// The component reads copy from the phase, so the listener path
// (applySyncProgress) is what drives these renders — including the `message`
// field, which must never leak into the UI.
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn() }));
vi.mock('$lib/stores/toast.svelte', () => ({ toast: { showToast: vi.fn() } }));
vi.mock('$lib/stores/auth.svelte', () => ({
  auth: { serverUrl: null, username: null, token: null, salt: null },
}));

import SyncProgressBar from '../SyncProgressBar.svelte';
import { invoke } from '@tauri-apps/api/core';
import { syncProgress } from '$lib/stores/sync-progress.svelte';
import { applySyncProgress, type SyncProgressEvent } from '$lib/services/sync';

function visibleText(container: HTMLElement): string {
  return (container.textContent ?? '').replace(/\s+/g, ' ').trim();
}

async function emit(progress: SyncProgressEvent): Promise<void> {
  applySyncProgress(progress);
  await tick();
}

describe('SyncProgressBar (CS-3 phase 2 — phase-derived progress copy)', () => {
  beforeEach(() => {
    syncProgress.startSync();
  });

  afterEach(() => {
    cleanup();
  });

  it('renders nothing when no sync is running', () => {
    syncProgress.completeSync();
    const { container } = render(SyncProgressBar);
    expect(container.querySelector('[role="progressbar"]')).toBeNull();
    expect(visibleText(container)).toBe('');
  });

  it('shows a neutral label before the first progress event — never a 0-of-0 counter', () => {
    const { container } = render(SyncProgressBar);
    const text = visibleText(container);
    expect(text).toContain('Syncing library...');
    expect(text).not.toContain('0 of 0');
    expect(container.querySelector('[role="progressbar"]')).not.toHaveAttribute('aria-valuenow');
  });

  it('derives the label from the phase, never from the backend message', async () => {
    const { container } = render(SyncProgressBar);
    const labels: Array<[SyncProgressEvent['phase'], string]> = [
      ['artists', 'Syncing artists...'],
      ['albums', 'Syncing albums...'],
      ['tracks', 'Syncing tracks...'],
      ['finalizing', 'Finalizing your library...'],
    ];

    for (const [phase, label] of labels) {
      await emit({ phase, completed: 1, total: 4, message: 'RAW_BACKEND_DIAGNOSTIC' });
      const text = visibleText(container);
      expect(text).toContain(label);
      expect(text).not.toContain('RAW_BACKEND_DIAGNOSTIC');
    }
  });

  it('shows a phase-correct unit for artists and albums', async () => {
    const { container } = render(SyncProgressBar);

    await emit({ phase: 'artists', completed: 3, total: 12, message: 'Syncing Artists...' });
    let text = visibleText(container);
    expect(text).toContain('3 of 12 artists');
    expect(text).not.toContain('albums');

    await emit({ phase: 'albums', completed: 120, total: 400, message: 'Syncing Albums...' });
    text = visibleText(container);
    expect(text).toContain('120 of 400 albums');
    expect(text).not.toContain('artists');
  });

  it('shows unit-free progress during the tracks phase (it counts album fetches, not tracks)', async () => {
    const { container } = render(SyncProgressBar);

    await emit({ phase: 'tracks', completed: 12, total: 40, message: 'Syncing Tracks...' });
    const text = visibleText(container);
    expect(text).toContain('Syncing tracks...');
    expect(text).toContain('30%');
    // Neither a false "tracks" claim nor the stale "albums" unit.
    expect(text).not.toContain('albums');
    expect(text).not.toContain('12 of 40');
  });

  it('renders finalizing as indeterminate — its totals restart mid-phase', async () => {
    const { container } = render(SyncProgressBar);

    await emit({ phase: 'finalizing', completed: 5, total: 5, message: 'Syncing Playlists...' });
    expect(visibleText(container)).toContain('Finalizing your library...');
    expect(visibleText(container)).not.toMatch(/\d+ of \d+/);
    expect(container.querySelector('[role="progressbar"]')).not.toHaveAttribute('aria-valuenow');

    // Favorites sub-step restarts the counts inside the same phase.
    await emit({ phase: 'finalizing', completed: 0, total: 1, message: 'Syncing Favorites...' });
    expect(visibleText(container)).toContain('Finalizing your library...');
    expect(visibleText(container)).not.toMatch(/\d+ of \d+/);
    expect(container.querySelector('[role="progressbar"]')).not.toHaveAttribute('aria-valuenow');
  });

  it('never renders "0 of 0 albums" (or any 0-of-0 counter) during a normal non-empty sync', async () => {
    const { container } = render(SyncProgressBar);
    const sequence: SyncProgressEvent[] = [
      // Pre-first-event window (run started, no counts yet).
      { phase: 'artists', completed: 0, total: 3, message: 'Syncing Artists...' },
      { phase: 'artists', completed: 3, total: 3, message: 'Syncing Artists...' },
      { phase: 'albums', completed: 0, total: 5, message: 'Syncing Albums...' },
      { phase: 'albums', completed: 5, total: 5, message: 'Syncing Albums...' },
      { phase: 'tracks', completed: 0, total: 5, message: 'Syncing Tracks...' },
      { phase: 'tracks', completed: 3, total: 5, message: 'Syncing Tracks...' },
      { phase: 'tracks', completed: 5, total: 5, message: 'Syncing Tracks...' },
      { phase: 'finalizing', completed: 0, total: 2, message: 'Syncing Playlists...' },
      { phase: 'finalizing', completed: 2, total: 2, message: 'Syncing Playlists...' },
      { phase: 'finalizing', completed: 0, total: 1, message: 'Syncing Favorites...' },
      { phase: 'finalizing', completed: 1, total: 1, message: 'Syncing Favorites...' },
    ];

    // The bare pre-event window is part of every normal sync too.
    expect(visibleText(container)).not.toContain('0 of 0');

    for (const event of sequence) {
      await emit(event);
      const text = visibleText(container);
      expect(text).not.toContain('0 of 0');
      expect(text).toMatch(
        /Syncing library\.\.\.|Syncing (artists|albums|tracks)\.\.\.|Finalizing your library\.\.\./,
      );
      expect(container.querySelector('[role="progressbar"]')).not.toBeNull();
    }
  });

  it('an empty library renders a sensible indeterminate state, never a broken counter', async () => {
    const { container } = render(SyncProgressBar);
    // The contract for an empty library: core phases report (0, 0), then the
    // favorites step runs 0/1 → 1/1 (sync_engine.rs empty-library test).
    const emptyLibrary: SyncProgressEvent[] = [
      { phase: 'artists', completed: 0, total: 0 },
      { phase: 'albums', completed: 0, total: 0 },
      { phase: 'tracks', completed: 0, total: 0 },
      { phase: 'finalizing', completed: 0, total: 0 },
      { phase: 'finalizing', completed: 0, total: 1, message: 'Syncing Favorites...' },
      { phase: 'finalizing', completed: 1, total: 1, message: 'Syncing Favorites...' },
    ];

    expect(visibleText(container)).not.toContain('0 of 0');

    for (const event of emptyLibrary) {
      await emit(event);
      const text = visibleText(container);
      expect(text).not.toContain('0 of 0');
      expect(text).toMatch(
        /Syncing library\.\.\.|Syncing (artists|albums|tracks)\.\.\.|Finalizing your library\.\.\./,
      );
      const bar = container.querySelector('[role="progressbar"]');
      expect(bar).not.toBeNull();
      // Unknown totals never claim a number.
      if (event.total === 0) {
        expect(bar).not.toHaveAttribute('aria-valuenow');
      }
    }
  });

  it('exposes determinate progress via aria and drops valuenow when indeterminate', async () => {
    const { container } = render(SyncProgressBar);

    await emit({ phase: 'albums', completed: 100, total: 400 });
    let bar = container.querySelector('[role="progressbar"]')!;
    expect(bar).toHaveAttribute('aria-valuenow', '25');
    expect(bar).toHaveAttribute('aria-valuetext', '100 of 400 albums');
    expect(bar).toHaveAttribute('aria-valuemin', '0');
    expect(bar).toHaveAttribute('aria-valuemax', '100');
    expect(bar).toHaveAccessibleName('Sync progress');

    await emit({ phase: 'albums', completed: 0, total: 0 });
    bar = container.querySelector('[role="progressbar"]')!;
    expect(bar).not.toHaveAttribute('aria-valuenow');
    expect(bar).not.toHaveAttribute('aria-valuetext');
  });

  it('never renders a raw backend diagnostic as progress copy', async () => {
    const { container } = render(SyncProgressBar);

    await emit({
      phase: 'artists',
      completed: 2,
      total: 12,
      message: 'SQLITE_CORRUPT: database disk image is malformed',
    });

    const text = visibleText(container);
    expect(text).toContain('Syncing artists...');
    expect(text).toContain('2 of 12 artists');
    expect(text).not.toContain('SQLITE_CORRUPT');
    expect(text).not.toContain('database disk image');
  });

  it('keeps the failure alert (failure reason is intentionally shown there)', () => {
    syncProgress.failSync('network timeout');
    const { container } = render(SyncProgressBar);

    const alert = container.querySelector('[role="alert"]');
    expect(alert).not.toBeNull();
    expect(visibleText(container)).toContain('Sync failed: network timeout');
    expect(visibleText(container)).toContain('Dismiss');
  });

  it('shows the empty-library sentence whole — its second half is what says the albums are not current (ticket 61)', () => {
    // What the client sends when a server answers getArtists with code 70: the
    // cached library is deliberately kept (ticket 10), so the sentence has to
    // survive the display boundary intact for a stale library to be legible.
    syncProgress.failSync(
      'getArtists failed: the server reports an empty library. Nothing on this device was changed.',
    );
    const { container } = render(SyncProgressBar);

    expect(visibleText(container)).toContain(
      'Sync failed: getArtists failed: the server reports an empty library. Nothing on this device was changed.',
    );
  });

  it('ships a reduced-motion guard for the indeterminate animation', () => {
    const source = readFileSync(
      resolve(process.cwd(), 'src/lib/components/Common/SyncProgressBar.svelte'),
      'utf8',
    );
    expect(source).toContain('prefers-reduced-motion');
    expect(source).toMatch(/animation:\s*none/);
  });
});

describe('SyncProgressBar — raw backend error at the failure alert (ticket 05)', () => {
  // Worst-case backend-shaped fixture from the ticket: Rust enum wrapper +
  // credentialed URL. Nothing in this form may reach the DOM.
  const RAW_BACKEND = 'AppError::Network(https://user:pass@host/rest/ping?t=abc)';

  beforeEach(() => {
    syncProgress.startSync();
  });

  afterEach(() => {
    cleanup();
  });

  it('drops a backend-shaped diagnostic instead of rendering it', () => {
    syncProgress.failSync(RAW_BACKEND);
    const { container } = render(SyncProgressBar);

    const alert = container.querySelector('[role="alert"]');
    expect(alert).not.toBeNull();
    const text = visibleText(container);
    expect(text).toContain('Sync failed');
    expect(text).not.toContain(RAW_BACKEND);
    expect(text).not.toContain('AppError');
    expect(text).not.toContain('user:pass');
    expect(text).not.toContain('://');
    expect(text).not.toContain('t=abc');
  });

  it('redacts credentials but keeps the informative part of a sentence', () => {
    syncProgress.failSync('Network error: authentication failed for u=alice&t=deadbeef');
    const { container } = render(SyncProgressBar);

    const text = visibleText(container);
    expect(text).toContain('Sync failed: Network error: authentication failed');
    expect(text).toContain('[redacted]');
    expect(text).not.toContain('deadbeef');
    expect(text).not.toContain('u=alice');
  });

  it('passes fixed client strings through untouched (sanitization is idempotent)', () => {
    syncProgress.failSync('Network error: Connection failed');
    const { container } = render(SyncProgressBar);

    expect(visibleText(container)).toContain('Sync failed: Network error: Connection failed');
  });

  it('drops a server_msg-shaped payload', () => {
    syncProgress.failSync('server_msg: <error>Invalid token t=abc123</error>');
    const { container } = render(SyncProgressBar);

    const text = visibleText(container);
    expect(text).toContain('Sync failed');
    expect(text).not.toContain('server_msg');
    expect(text).not.toContain('abc123');
  });
});

describe('SyncProgressBar — cancel', () => {
  beforeEach(() => {
    syncProgress.startSync();
    vi.mocked(invoke).mockClear();
  });

  afterEach(() => {
    cleanup();
  });

  it('offers a Cancel action while the run is in flight', () => {
    const { container } = render(SyncProgressBar);
    const cancel = container.querySelector('button[aria-label="Cancel sync"]');
    expect(cancel).not.toBeNull();
    expect(cancel).toHaveTextContent('Cancel');
  });

  it('asks the backend to stop the in-flight run', async () => {
    const { container } = render(SyncProgressBar);
    const cancel = container.querySelector<HTMLButtonElement>('button[aria-label="Cancel sync"]')!;

    await cancel.click();
    await tick();

    expect(invoke).toHaveBeenCalledWith('start_sync', { cancel: true });
  });

  it('offers nothing to cancel once the run has settled', () => {
    syncProgress.completeSync();
    const { container } = render(SyncProgressBar);
    expect(container.querySelector('button')).toBeNull();
  });
});
