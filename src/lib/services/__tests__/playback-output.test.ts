import { afterEach, describe, it, expect, vi } from 'vitest';
import {
  JukeboxOutput,
  LocalOutput,
  type JukeboxObserver,
  type LocalPlaybackHost,
} from '../playback-output';
import { parseTrackId } from '../../types/brand';
import type { JukeboxStatus, JukeboxTrack } from '../jukebox';
import type { TrackRow } from '../types';

const id = (value: string) => {
  const parsed = parseTrackId(value);
  if (!parsed) throw new Error(`bad track id ${value}`);
  return parsed;
};

function entry(value: string, title = value): JukeboxTrack {
  return {
    id: id(value),
    title,
    artist: 'Artist',
    album: 'Album',
    duration: 180,
    cover_art: null,
    bit_rate: null,
    suffix: null,
    sampling_rate: null,
    bit_depth: null,
    channel_count: null,
  };
}

function status(overrides: Partial<JukeboxStatus> = {}): JukeboxStatus {
  return {
    currentIndex: 0,
    playing: false,
    gain: 0.5,
    positionSecs: 0,
    hasEntries: true,
    entries: [entry('t1')],
    ...overrides,
  };
}

function observer(): JukeboxObserver & {
  onTarget: ReturnType<typeof vi.fn>;
  onProjection: ReturnType<typeof vi.fn>;
  onToast: ReturnType<typeof vi.fn>;
  captureTrackMeta: ReturnType<typeof vi.fn>;
  onTime: ReturnType<typeof vi.fn>;
} {
  return {
    onTarget: vi.fn(),
    onProjection: vi.fn(),
    onToast: vi.fn(),
    captureTrackMeta: vi.fn(),
    onTime: vi.fn(),
  };
}

function row(value: string): TrackRow {
  return {
    id: value,
    title: value,
    album: 'Album',
    artist: 'Artist',
    track: 1,
    year: 2024,
    genre: 'Rock',
    cover_art: null,
    size: 1024,
    duration: 180,
    bit_rate: 320,
    path: null,
    album_id: 'album',
    artist_id: 'artist',
    starred: null,
  };
}

afterEach(() => {
  vi.useRealTimers();
});

describe('JukeboxOutput', () => {
  it('connects with the current queue, publishes a projection and polls status', async () => {
    vi.useFakeTimers();
    const o = observer();
    const control = vi
      .fn()
      .mockResolvedValueOnce(status({ entries: [], hasEntries: false }))
      .mockResolvedValueOnce(status({ entries: [entry('t1'), entry('t2')], hasEntries: true }))
      .mockResolvedValueOnce(
        status({
          currentIndex: 1,
          entries: [entry('t1'), entry('t2')],
          hasEntries: true,
        }),
      )
      .mockResolvedValueOnce(
        status({
          currentIndex: 1,
          entries: [entry('t1'), entry('t2')],
          hasEntries: true,
        }),
      )
      .mockResolvedValueOnce(
        status({ currentIndex: 1, playing: true, positionSecs: 7, hasEntries: false, entries: [] }),
      );

    const output = new JukeboxOutput({
      serverUrl: 'https://music.example.org/subsonic',
      observer: o,
      control,
    });
    const onTakeOver = vi.fn();

    await expect(
      output.connect({
        getQueue: () => ({ songIds: ['t1', 't2'], currentIndex: 1 }),
        onTakeOver,
      }),
    ).resolves.toBe(true);

    expect(control.mock.calls.map(([command]) => command)).toEqual([
      { action: 'get' },
      { action: 'set', songIds: ['t1', 't2'] },
      { action: 'skip', index: 1, offset: 0 },
      { action: 'get' },
    ]);
    expect(onTakeOver).toHaveBeenCalledOnce();
    expect(o.onTarget).toHaveBeenLastCalledWith(
      expect.objectContaining({
        kind: 'jukebox',
        serverName: 'music.example.org',
        syncing: false,
      }),
    );
    expect(o.onProjection).toHaveBeenLastCalledWith(
      expect.objectContaining({
        currentIndex: 1,
        currentTrack: expect.objectContaining({ id: 't2' }),
        queue: expect.arrayContaining([expect.objectContaining({ id: 't1' })]),
      }),
    );

    await vi.advanceTimersByTimeAsync(2000);

    expect(control).toHaveBeenCalledWith({ action: 'status' });
    expect(control).toHaveBeenCalledWith({ action: 'get' });
    expect(o.onProjection).toHaveBeenLastCalledWith(
      expect.objectContaining({
        isPlaying: true,
        currentTime: 7,
        queue: expect.arrayContaining([expect.objectContaining({ id: 't2' })]),
      }),
    );

    output.close();
    await vi.advanceTimersByTimeAsync(4000);
    expect(control.mock.calls.filter(([c]) => c.action === 'status')).toHaveLength(1);
  });

  it('maps playback controls onto jukebox commands', async () => {
    const o = observer();
    const control = vi.fn(async () => status());
    const output = new JukeboxOutput({
      serverUrl: 'https://music.example.org',
      observer: o,
      control,
    });
    await output.connect({
      getQueue: () => ({ songIds: [], currentIndex: null }),
      onTakeOver: () => {},
    });
    control.mockClear();

    output.togglePlay();
    await Promise.resolve();
    expect(control).toHaveBeenLastCalledWith({ action: 'start' });

    const playingControl = vi.fn(async () => status({ playing: true }));
    const playing = new JukeboxOutput({
      serverUrl: 'https://music.example.org',
      observer: o,
      control: playingControl,
    });
    await playing.connect({
      getQueue: () => ({ songIds: [], currentIndex: null }),
      onTakeOver: () => {},
    });
    playingControl.mockClear();
    playing.togglePlay();
    await Promise.resolve();
    expect(playingControl).toHaveBeenLastCalledWith({ action: 'stop' });

    control.mockClear();
    await output.playTrack(row('t2'), [row('t1'), row('t2')]);
    expect(control.mock.calls.map(([command]) => command)).toEqual([
      { action: 'set', songIds: ['t1', 't2'] },
      { action: 'skip', index: 1, offset: 0 },
      { action: 'start' },
    ]);
    expect(o.captureTrackMeta).toHaveBeenCalledWith([row('t1'), row('t2')]);

    control.mockClear();
    output.seek(42.4);
    expect(o.onTime).toHaveBeenCalledWith(42);
    expect(control).toHaveBeenCalledWith({ action: 'skip', index: 0, offset: 42 });

    control.mockClear();
    await output.removeFromQueue(1);
    await output.addToQueue(row('t3'));
    await output.clearQueue();
    expect(control).toHaveBeenCalledWith({ action: 'remove', index: 1 });
    expect(control).toHaveBeenCalledWith({ action: 'add', songIds: ['t3'] });
    expect(control).toHaveBeenCalledWith({ action: 'clear' });

    control.mockClear();
    await output.playTrackInQueue(1);
    expect(control.mock.calls.map(([command]) => command)).toEqual([
      { action: 'skip', index: 1, offset: 0 },
      { action: 'start' },
    ]);

    control.mockClear();
    await output.play();
    await output.pause();
    expect(control).toHaveBeenCalledWith({ action: 'start' });
    expect(control).toHaveBeenCalledWith({ action: 'stop' });

    output.close();
    playing.close();
  });

  it('classifies command failures, keeps the last error and stops polling on close', async () => {
    const o = observer();
    const control = vi.fn().mockResolvedValue(status());
    control.mockResolvedValueOnce(status()).mockRejectedValueOnce(new Error('HTTP 501'));
    const output = new JukeboxOutput({
      serverUrl: 'https://music.example.org',
      observer: o,
      control,
    });
    await output.connect({
      getQueue: () => ({ songIds: [], currentIndex: null }),
      onTakeOver: () => {},
    });

    await expect(output.shuffleJukebox?.()).resolves.toBeUndefined();
    expect(o.onToast).toHaveBeenCalledWith(
      'Server Jukebox error',
      'This server does not support the Subsonic Jukebox endpoint.',
    );
    expect(o.onTarget).toHaveBeenLastCalledWith(
      expect.objectContaining({
        syncing: false,
        lastError: 'This server does not support the Subsonic Jukebox endpoint.',
      }),
    );
    output.close({ stopServer: true });
    expect(control).toHaveBeenLastCalledWith({ action: 'stop' });
  });
});

describe('LocalOutput', () => {
  it('delegates transport methods and keeps its target in sync', async () => {
    const target = {
      kind: 'local' as const,
      controllerKind: 'html' as const,
      deviceName: null,
    };
    const host: LocalPlaybackHost = {
      playTrack: vi.fn(async () => {}),
      togglePlay: vi.fn(),
      playNext: vi.fn(async () => {}),
      playPrevious: vi.fn(async () => {}),
      toggleShuffle: vi.fn(async () => {}),
      seek: vi.fn(),
      setVolume: vi.fn(),
      removeFromQueue: vi.fn(async () => {}),
      moveTrack: vi.fn(async () => {}),
      addToQueue: vi.fn(async () => {}),
      clearQueue: vi.fn(async () => {}),
      playTrackInQueue: vi.fn(async () => {}),
      play: vi.fn(async () => {}),
      pause: vi.fn(),
    };
    const onTarget = vi.fn();
    const output = new LocalOutput(host, target, onTarget);

    await output.playTrack(row('t1'), [row('t1')]);
    output.togglePlay();
    await output.playNext();
    await output.playPrevious(4);
    await output.toggleShuffle();
    output.seek(12);
    output.setVolume(0.3);
    await output.removeFromQueue(2);
    await output.moveTrack(0, 1);
    await output.addToQueue(row('t2'));
    await output.clearQueue();
    await output.playTrackInQueue(0);
    await output.play();
    await output.pause();

    expect(host.playTrack).toHaveBeenCalledWith(row('t1'), [row('t1')]);
    expect(host.playPrevious).toHaveBeenCalledWith(4);
    expect(host.seek).toHaveBeenCalledWith(12);
    expect(host.setVolume).toHaveBeenCalledWith(0.3);
    expect(host.play).toHaveBeenCalledOnce();
    expect(host.pause).toHaveBeenCalledOnce();

    output.controllerChanged('engine', 'Focusrite');
    expect(onTarget).toHaveBeenLastCalledWith({
      kind: 'local',
      controllerKind: 'engine',
      deviceName: 'Focusrite',
    });
    output.controllerChanged('html', undefined);
    expect(onTarget).toHaveBeenLastCalledWith({
      kind: 'local',
      controllerKind: 'html',
      deviceName: 'Focusrite',
    });
    output.deviceChanged('Headphones');
    expect(onTarget).toHaveBeenLastCalledWith({
      kind: 'local',
      controllerKind: 'html',
      deviceName: 'Headphones',
    });
  });
});
