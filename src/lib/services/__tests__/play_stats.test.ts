import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
}));

import { invoke } from '@tauri-apps/api/core';
import {
  recordLocalPlay,
  topArtistsFromHistory,
  presenceStats,
  remotePresenceStats,
  reconcilePlayStats,
} from '../play_stats';
import type { PlayedTrackRow } from '../types';

/**
 * Ticket 17 — local play recording and server reconciliation.
 *
 * The backend does the merging (`merge_pair`: count = max, timestamp = later,
 * null loses); these tests pin the *frontend* half of the contract: what we
 * send, what we map presence into, and that reconciliation can never reject.
 */

const mockedInvoke = vi.mocked(invoke);

function makeRow(overrides: Partial<PlayedTrackRow> = {}): PlayedTrackRow {
  return {
    id: 't1',
    title: 'Song',
    album: 'Album',
    artist: 'Artist',
    cover_art: null,
    duration: 100,
    play_count: 3,
    last_played_at: '2026-10-01 10:00:00',
    ...overrides,
  };
}

/** A now-playing entry with every field the type requires. */
function np(id: string) {
  return {
    id,
    title: 'Playing',
    artist: null,
    album: null,
    duration: 100,
    cover_art: null,
    username: null,
    player_name: null,
  };
}

beforeEach(() => {
  mockedInvoke.mockReset();
  mockedInvoke.mockResolvedValue(null);
});

afterEach(() => {
  vi.restoreAllMocks();
});

describe('recordLocalPlay', () => {
  it('does not record below the eligibility threshold', async () => {
    await recordLocalPlay('t1', 100, 49); // under min(50, 240)
    await recordLocalPlay('t1', 30, 30); // duration ≤ 30s is never a play
    await recordLocalPlay('t1', 100, Number.NaN);
    expect(mockedInvoke).not.toHaveBeenCalled();
  });

  it('records at the threshold with the exact invoke contract', async () => {
    await recordLocalPlay('t1', 100, 50);
    expect(mockedInvoke).toHaveBeenCalledTimes(1);
    expect(mockedInvoke).toHaveBeenCalledWith('record_playback', {
      trackId: 't1',
      duration: 100,
      position: 50,
    });
  });

  it('never records the pseudo local-file entry (it has no row)', async () => {
    await recordLocalPlay('local', 100, 90);
    expect(mockedInvoke).not.toHaveBeenCalled();
  });

  it('swallows a backend failure — logged through redaction, never thrown', async () => {
    const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {});
    mockedInvoke.mockRejectedValueOnce(new Error('database is locked (detail)'));

    await expect(recordLocalPlay('t1', 100, 60)).resolves.toBeUndefined();

    expect(errSpy).toHaveBeenCalledWith(
      'record_playback failed:',
      expect.stringContaining('database is locked'),
    );
  });
});

describe('topArtistsFromHistory', () => {
  it('returns distinct artists, most recent first, respecting the limit', () => {
    const rows = [
      makeRow({ id: 'a', artist: 'Alpha' }),
      makeRow({ id: 'b', artist: 'Beta' }),
      makeRow({ id: 'c', artist: 'Alpha' }), // dup — most recent already first
      makeRow({ id: 'd', artist: '  Gamma  ' }),
    ];
    expect(topArtistsFromHistory(rows, 5)).toEqual(['Alpha', 'Beta', 'Gamma']);
    expect(topArtistsFromHistory(rows, 2)).toEqual(['Alpha', 'Beta']);
  });

  it('skips rows without a usable artist', () => {
    const rows = [
      makeRow({ artist: null }),
      makeRow({ artist: '   ' }),
      makeRow({ artist: 'Keeper' }),
    ];
    expect(topArtistsFromHistory(rows, 5)).toEqual(['Keeper']);
    expect(topArtistsFromHistory([], 5)).toEqual([]);
    expect(topArtistsFromHistory(null as unknown as PlayedTrackRow[], 5)).toEqual([]);
  });
});

describe('presence → PlayStat mapping', () => {
  it('credits one play with a null timestamp, deduplicated', () => {
    expect(presenceStats(['t2', 't1', 't2', '', 't1'])).toEqual([
      { track_id: 't2', play_count: 1, last_played_at: null },
      { track_id: 't1', play_count: 1, last_played_at: null },
    ]);
    expect(presenceStats([])).toEqual([]);
  });

  it('only counts SERVER presence — local samples never invent stats', () => {
    const stats = remotePresenceStats({ source: 'server', entries: [np('np1')] }, [
      { source: 'server', tracks: [makeRow({ id: 'ts1' })] },
      { source: 'unsupported', tracks: [makeRow({ id: 'lx1' })] },
      null,
    ]);
    expect(stats).toEqual([
      { track_id: 'np1', play_count: 1, last_played_at: null },
      { track_id: 'ts1', play_count: 1, last_played_at: null },
    ]);

    expect(remotePresenceStats({ source: 'unsupported', entries: [np('x')] }, [])).toEqual([]);
  });
});

describe('reconcilePlayStats', () => {
  /** Route the four commands the flow uses; everything else fails loudly. */
  function routeInvoke(handlers: Record<string, (args: unknown) => unknown>) {
    mockedInvoke.mockImplementation(async (cmd: string, args?: unknown) => {
      const handler = handlers[cmd];
      if (!handler) throw new Error(`unexpected command in reconcile: ${cmd}`);
      return handler(args);
    });
  }

  it('probes artists from local history, maps presence, and applies', async () => {
    const rows = [
      makeRow({ id: 'r1', artist: 'Alpha' }),
      makeRow({ id: 'r2', artist: 'Beta' }),
      makeRow({ id: 'r3', artist: 'Alpha' }),
    ];
    const seen: Array<{ cmd: string; args: unknown }> = [];
    routeInvoke({
      get_recently_played: () => rows,
      get_now_playing_remote: () => ({
        source: 'server',
        entries: [np('np1')],
      }),
      get_top_songs_remote: (args) => {
        seen.push({ cmd: 'get_top_songs_remote', args });
        return { source: 'server', tracks: [makeRow({ id: `top-${(args as { artistName: string }).artistName}` })] };
      },
      apply_server_play_stats: (args) => {
        seen.push({ cmd: 'apply_server_play_stats', args });
        return 2;
      },
    });

    await expect(reconcilePlayStats()).resolves.toBe(2);

    // One probe per DISTINCT artist from the history rows.
    expect(
      seen.filter((s) => s.cmd === 'get_top_songs_remote').map((s) => (s.args as { artistName: string }).artistName),
    ).toEqual(['Alpha', 'Beta']);
    // Presence only: one play, null stamp — merges can only raise counts.
    expect(seen.find((s) => s.cmd === 'apply_server_play_stats')?.args).toEqual({
      stats: [
        { track_id: 'np1', play_count: 1, last_played_at: null },
        { track_id: 'top-Alpha', play_count: 1, last_played_at: null },
        { track_id: 'top-Beta', play_count: 1, last_played_at: null },
      ],
    });
  });

  it('probes at most five distinct artists', async () => {
    const rows = Array.from({ length: 10 }, (_, i) =>
      makeRow({ id: `r${i}`, artist: `Artist ${i}` }),
    );
    const probed: string[] = [];
    routeInvoke({
      get_recently_played: () => rows,
      get_now_playing_remote: () => ({ source: 'server', entries: [] }),
      get_top_songs_remote: (args) => {
        probed.push((args as { artistName: string }).artistName);
        return { source: 'server', tracks: [] };
      },
      apply_server_play_stats: () => 0,
    });

    await reconcilePlayStats();
    expect(probed).toHaveLength(5);
  });

  it('does not call apply when the server knows nothing new', async () => {
    const apply = vi.fn();
    routeInvoke({
      get_recently_played: () => [makeRow({ artist: 'Alpha' })],
      get_now_playing_remote: () => ({ source: 'server', entries: [] }),
      get_top_songs_remote: () => ({ source: 'server', tracks: [] }),
      apply_server_play_stats: apply,
    });

    await expect(reconcilePlayStats()).resolves.toBe(0);
    expect(apply).not.toHaveBeenCalled();
  });

  it('degrades to 0 when local history cannot be read (offline, no DB)', async () => {
    mockedInvoke.mockRejectedValue(new Error('no active server partition'));

    await expect(reconcilePlayStats()).resolves.toBe(0);
  });

  it('never rejects — an apply failure leaves local truth standing', async () => {
    const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {});
    routeInvoke({
      get_recently_played: () => [makeRow({ artist: 'Alpha' })],
      get_now_playing_remote: () => ({
        source: 'server',
        entries: [np('np1')],
      }),
      get_top_songs_remote: () => ({ source: 'server', tracks: [] }),
      apply_server_play_stats: () => {
        throw new Error('apply blew up');
      },
    });

    await expect(reconcilePlayStats()).resolves.toBe(0);
    errSpy.mockRestore();
  });
});
