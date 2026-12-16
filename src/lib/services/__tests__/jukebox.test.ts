import { describe, it, expect, vi, beforeEach } from 'vitest';

const invokeMock = vi.hoisted(() => vi.fn());

vi.mock('@tauri-apps/api/core', () => ({
  invoke: invokeMock,
}));

import {
  buildJukeboxInvokeArgs,
  classifyJukeboxError,
  formatOutputServerLabel,
  jukeboxControl,
  jukeboxEntriesToQueuedTracks,
  mapJukeboxStatusDto,
  mergeJukeboxStatus,
} from '../jukebox';

describe('jukebox service', () => {
  beforeEach(() => {
    invokeMock.mockReset();
  });

  it('builds validated IPC arguments for every JukeboxCommand variant', () => {
    expect(buildJukeboxInvokeArgs({ action: 'get' })).toEqual({ action: 'get' });
    expect(buildJukeboxInvokeArgs({ action: 'status' })).toEqual({ action: 'status' });
    expect(buildJukeboxInvokeArgs({ action: 'start' })).toEqual({ action: 'start' });
    expect(buildJukeboxInvokeArgs({ action: 'stop' })).toEqual({ action: 'stop' });
    expect(buildJukeboxInvokeArgs({ action: 'clear' })).toEqual({ action: 'clear' });
    expect(buildJukeboxInvokeArgs({ action: 'shuffle' })).toEqual({ action: 'shuffle' });

    expect(buildJukeboxInvokeArgs({ action: 'setGain', gain: 1.8 })).toEqual({
      action: 'setGain',
      gain: 1,
    });
    expect(buildJukeboxInvokeArgs({ action: 'setGain', gain: -0.4 })).toEqual({
      action: 'setGain',
      gain: 0,
    });
    expect(buildJukeboxInvokeArgs({ action: 'setGain', gain: Number.NaN })).toEqual({
      action: 'setGain',
      gain: 1,
    });

    expect(buildJukeboxInvokeArgs({ action: 'skip', index: 2.9, offset: 41.6 })).toEqual({
      action: 'skip',
      index: 2,
      offset: 42,
    });
    expect(buildJukeboxInvokeArgs({ action: 'skip', index: -3 })).toEqual({
      action: 'skip',
      index: 0,
    });

    expect(buildJukeboxInvokeArgs({ action: 'remove', index: 4 })).toEqual({
      action: 'remove',
      index: 4,
    });
    expect(buildJukeboxInvokeArgs({ action: 'add', songIds: ['tr-1', '  ', 'tr-2'] })).toEqual({
      action: 'add',
      songIds: ['tr-1', 'tr-2'],
    });
    expect(buildJukeboxInvokeArgs({ action: 'set', songIds: ['tr-9'] })).toEqual({
      action: 'set',
      songIds: ['tr-9'],
    });
  });

  it('maps DTO responses and drops empty track identifiers', () => {
    const mapped = mapJukeboxStatusDto({
      current_index: 0,
      playing: true,
      gain: 1.4,
      position_secs: 28,
      has_entries: true,
      entries: [
        {
          id: 'tr-1',
          title: 'Breakwater',
          artist: 'Aurora Vale',
          album: 'Tidal Rooms',
          duration: 312,
          cover_art: 'cov-1',
          bit_rate: 940,
          suffix: 'flac',
          sampling_rate: 44100,
          bit_depth: 16,
          channel_count: 2,
        },
        {
          id: '   ',
          title: 'Invalid blank id',
        },
      ],
    });

    expect(mapped.gain).toBe(1);
    expect(mapped.playing).toBe(true);
    expect(mapped.currentIndex).toBe(0);
    expect(mapped.entries).toHaveLength(1);
    expect(mapped.entries[0]?.title).toBe('Breakwater');

    const queued = jukeboxEntriesToQueuedTracks(mapped.entries);
    expect(queued).toEqual([
      {
        id: 'tr-1',
        title: 'Breakwater',
        artist: 'Aurora Vale',
        duration: 312,
        cover_art: 'cov-1',
        starred: null,
      },
    ]);
  });

  it('preserves cached entries when status poll returns status-only payload', () => {
    const initial = mapJukeboxStatusDto({
      current_index: 0,
      playing: true,
      gain: 0.75,
      position_secs: 10,
      has_entries: true,
      entries: [{ id: 'tr-1', title: 'Track One', duration: 180 }],
    });
    const polled = mapJukeboxStatusDto({
      current_index: 0,
      playing: true,
      gain: 0.75,
      position_secs: 14,
      has_entries: false,
      entries: [],
    });

    const merged = mergeJukeboxStatus(initial, polled);
    expect(merged.positionSecs).toBe(14);
    expect(merged.entries).toHaveLength(1);
    expect(merged.entries[0]?.id).toBe('tr-1');
  });

  it('classifies permission denied, unsupported servers, and redacts credentials', () => {
    expect(
      classifyJukeboxError(
        new Error('jukeboxControl failed: User is not authorized for this operation.'),
      ),
    ).toEqual({
      kind: 'unauthorized',
      message: 'This account is not authorized for Server Jukebox control.',
    });

    expect(classifyJukeboxError(new Error('HTTP 404 Not Found'))).toEqual({
      kind: 'unsupported',
      message: 'This server does not support the Subsonic Jukebox endpoint.',
    });

    const redacted = classifyJukeboxError(
      new Error(
        'Request failed: https://demo.example.com/rest/jukeboxControl?u=alice&t=secret&s=salt',
      ),
    );
    expect(redacted.kind).toBe('unavailable');
    expect(redacted.message).not.toContain('alice');
    expect(redacted.message).not.toContain('secret');
    expect(redacted.message).toContain('[redacted]');
  });

  it('invokes jukebox_control through Tauri IPC', async () => {
    invokeMock.mockResolvedValueOnce({
      current_index: 0,
      playing: true,
      gain: 0.8,
      position_secs: 5,
      has_entries: true,
      entries: [{ id: 'tr-1', title: 'Track One', duration: 200 }],
    });

    const res = await jukeboxControl({ action: 'get' });
    expect(invokeMock).toHaveBeenCalledWith('jukebox_control', { action: 'get' });
    expect(res.playing).toBe(true);
    expect(res.entries[0]?.title).toBe('Track One');
    expect(formatOutputServerLabel('https://music.example.org:4533/subsonic')).toBe(
      'music.example.org:4533',
    );
  });
});
