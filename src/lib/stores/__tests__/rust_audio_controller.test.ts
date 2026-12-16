import { describe, it, expect, beforeEach, vi } from 'vitest';

/**
 * Contract tests for RustAudioController — the adapter over the native engine's
 * Tauri surface (slice 19f-d-2).
 *
 * Two things are being pinned here, and neither is DSP (that is the engine's own
 * Rust tests): that **the adapter obeys the `AudioController` contract** the
 * player already relies on (events, optimistic play/pause, a load that a `play()`
 * can race), and that **the capability flags are honest** — the engine applies
 * ReplayGain and joins its own tracks, and it has no rate control at all, so a
 * caller that assumed otherwise would double a gain, layer two crossfades, or
 * offer a speed chip that does nothing.
 */

const TRACK = {
  sampleRate: 44100,
  channels: 2,
  codec: 'flac',
  bitsPerSample: 24,
  durationSeconds: 180,
  device: { sampleRate: 44100, channels: 2 },
  gainDb: 0,
};

const STATUS = {
  state: 'idle',
  positionSeconds: 0,
  durationSeconds: null,
  trackGeneration: 0,
  underruns: 0,
  hasNext: false,
};

const mockInvoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
}));

const mockUnlisten = vi.fn();
const mockListen = vi.fn(
  async (_event: string, _handler: (event: { payload: unknown }) => void) => mockUnlisten,
);
vi.mock('@tauri-apps/api/event', () => ({
  listen: (event: string, handler: (event: { payload: unknown }) => void) =>
    mockListen(event, handler),
}));

import { RustAudioController, ENGINE_COMMANDS, ENGINE_EVENTS } from '../audio_controller';
import { NO_REPLAY_GAIN } from '../../services/replaygain';

/** The handlers `attach()` registered, keyed by event name. */
function listeners(): Map<string, (event: { payload: unknown }) => void> {
  const installed = new Map<string, (event: { payload: unknown }) => void>();
  for (const [event, handler] of mockListen.mock.calls) installed.set(event, handler);
  return installed;
}

/** A controller whose engine is already up, which is the state most tests need. */
async function started(): Promise<RustAudioController> {
  const controller = new RustAudioController();
  await controller.start();
  return controller;
}

beforeEach(() => {
  vi.clearAllMocks();
  mockInvoke.mockImplementation(async (command: string) => {
    if (command === ENGINE_COMMANDS.load || command === ENGINE_COMMANDS.queueNext) return TRACK;
    if (command === ENGINE_COMMANDS.status) return STATUS;
    return undefined;
  });
  mockListen.mockImplementation(
    async (_event: string, _handler: (event: { payload: unknown }) => void) => mockUnlisten,
  );
  vi.spyOn(console, 'error').mockImplementation(() => {});
});

describe('RustAudioController capabilities', () => {
  it('advertises volume, its own gain and its own transitions — and no rate control', () => {
    const controller = new RustAudioController();
    expect(controller.supportsVolume).toBe(true);
    // The engine applies ReplayGain in the pipeline, so the player must not also
    // fold computeGainFactor into setVolume.
    expect(controller.appliesReplayGain).toBe(true);
    // …and it does its own gapless seam and crossfade, so the player must not run
    // its second-element crossfade on top.
    expect(controller.handlesTransitions).toBe(true);
    // Ticket 57: the engine has no rate control, and the contract is that the UI
    // disables the speed chip rather than the controller ignoring a value.
    expect(controller.supportsPlaybackRate).toBe(false);
  });
});

describe('RustAudioController start', () => {
  it('subscribes to all four events before it starts the engine, and only once', async () => {
    const controller = new RustAudioController();
    await Promise.all([controller.start(), controller.start()]);

    expect(mockListen.mock.calls.map((call) => call[0])).toEqual([
      ENGINE_EVENTS.progress,
      ENGINE_EVENTS.state,
      ENGINE_EVENTS.trackChange,
      ENGINE_EVENTS.ended,
    ]);
    expect(mockInvoke).toHaveBeenCalledTimes(1);
    expect(mockInvoke).toHaveBeenCalledWith(ENGINE_COMMANDS.start);
    // Order matters: the reporter emits within 200 ms of the start, so a listener
    // installed afterwards could miss that audio is already running.
    expect(mockListen.mock.invocationCallOrder[0]).toBeLessThan(
      mockInvoke.mock.invocationCallOrder[0],
    );
  });

  it('unsubscribes and rethrows when the device cannot be opened', async () => {
    // This rejection is the whole reason the method is public: it is what the
    // selection turns into "play through the HTML element instead".
    mockInvoke.mockRejectedValueOnce({ type: 'System', message: 'no output device' });
    const controller = new RustAudioController();

    await expect(controller.start()).rejects.toEqual({
      type: 'System',
      message: 'no output device',
    });
    // Nothing left listening behind a start that failed.
    expect(mockUnlisten).toHaveBeenCalledTimes(4);
  });

  it('does not cache a failed start', async () => {
    mockInvoke.mockRejectedValueOnce(new Error('device busy'));
    const controller = new RustAudioController();
    await expect(controller.start()).rejects.toThrow('device busy');

    await expect(controller.start()).resolves.toBeUndefined();
    expect(mockInvoke).toHaveBeenLastCalledWith(ENGINE_COMMANDS.start);
  });

  it('exposes output device metadata returned by start', async () => {
    const device = {
      id: 'coreaudio:MacBook Pro Speakers',
      name: 'MacBook Pro Speakers',
      host: 'coreaudio',
      isDefault: true,
      sharedMode: false,
      sampleRate: 48000,
      channels: 2,
      minBufferFrames: 15,
      maxBufferFrames: 4096,
      fallbackNotice: null,
    };
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === ENGINE_COMMANDS.start) return device;
      return undefined;
    });
    const onDevice = vi.fn();
    const controller = new RustAudioController();
    controller.onDeviceChange(onDevice);
    await controller.start();

    expect(controller.deviceInfo).toEqual(device);
    expect(onDevice).toHaveBeenCalledWith(device);
  });
});

describe('RustAudioController transport', () => {
  it('loads a source, and a play() that beat it waits for the load', async () => {
    const controller = await started();
    const order: string[] = [];
    mockInvoke.mockImplementation(async (command: string) => {
      order.push(command);
      if (command === ENGINE_COMMANDS.load) {
        await new Promise((resolve) => setTimeout(resolve, 5));
        return TRACK;
      }
      return undefined;
    });

    controller.setSrc('/rest/stream?id=1');
    await controller.play();

    expect(order).toEqual([ENGINE_COMMANDS.load, ENGINE_COMMANDS.play]);
    expect(mockInvoke).toHaveBeenCalledWith(ENGINE_COMMANDS.load, {
      url: '/rest/stream?id=1',
      replayGain: { gainDb: 0, preampDb: 0, peak: null, preventClip: false },
    });
  });

  it('reports the decoder codec and source depth from the load result', async () => {
    const controller = await started();
    const formats: Array<{ codec: string; bitsPerSample: number | null }> = [];
    controller.onTrackFormat((info) => formats.push(info));

    controller.setSrc('/rest/stream?id=2');
    await controller.play();

    expect(formats).toHaveLength(1);
    expect(formats[0]).toMatchObject({ codec: 'flac', bitsPerSample: 24, sampleRate: 44100 });
  });

  it("announces the queued track's format at the seam, not when it is queued", async () => {
    const controller = await started();
    const formats: Array<{ codec: string; bitsPerSample: number | null }> = [];
    controller.onTrackFormat((info) => formats.push(info));

    await controller.queueNext('/rest/stream?id=3', 'gapless', 0, NO_REPLAY_GAIN);
    expect(formats).toHaveLength(0);

    listeners().get(ENGINE_EVENTS.trackChange)?.({
      payload: { trackGeneration: 1, durationSeconds: 180 },
    });
    expect(formats).toHaveLength(1);
    expect(formats[0]).toMatchObject({ codec: 'flac', bitsPerSample: 24 });
  });

  it('reports the duration and the gain the engine applied, from the load result', async () => {
    const controller = await started();
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === ENGINE_COMMANDS.load) return { ...TRACK, gainDb: -4.3 };
      return undefined;
    });
    const durations: number[] = [];
    const gains: number[] = [];
    controller.onLoadedMetadata((d) => durations.push(d));
    controller.onGainApplied((g) => gains.push(g));

    controller.setSrc('/rest/stream?id=2');
    await controller.play();

    expect(durations).toEqual([180]);
    expect(controller.duration).toBe(180);
    // The value ticket 54 will show: what the engine *actually* applied, after the
    // preamp and clip prevention, not what the tags asked for.
    expect(gains).toEqual([-4.3]);
  });

  it('reports a load failure through onError instead of rejecting play', async () => {
    const controller = await started();
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === ENGINE_COMMANDS.load) {
        throw { type: 'Network', message: 'audio fetch failed: HTTP 503' };
      }
      return undefined;
    });
    const errors: string[] = [];
    controller.onError((m) => errors.push(m));

    controller.setSrc('/rest/stream?id=3');
    // The failure has somewhere to go (the player's retry-then-skip), so play()
    // resolving is correct — a rejection here would be an unhandled one.
    await expect(controller.play()).resolves.toBeUndefined();
    expect(errors).toEqual(['audio fetch failed: HTTP 503']);
  });

  it('reports play and pause from the state event, once each', async () => {
    const controller = await started();
    const seen: string[] = [];
    controller.onPlay(() => seen.push('play'));
    controller.onPause(() => seen.push('pause'));
    const state = listeners().get(ENGINE_EVENTS.state)!;
    const payload = (value: string) => ({
      payload: { ...STATUS, state: value, trackGeneration: 1, durationSeconds: 10 },
    });

    state(payload('loading'));
    state(payload('ready'));
    state(payload('playing'));
    state(payload('playing'));
    state(payload('paused'));

    expect(seen).toEqual(['play', 'pause']);
    expect(controller.paused).toBe(true);
  });

  it('falls to not-paused as soon as play() is asked, before the event confirms', async () => {
    const controller = await started();
    const seen: string[] = [];
    controller.onPlay(() => seen.push('play'));
    controller.setSrc('/rest/stream?id=4');

    await controller.play();
    expect(controller.paused).toBe(false);
    expect(seen).toEqual(['play']);

    // The state event that arrives later agrees, so nothing is emitted twice.
    listeners()
      .get(ENGINE_EVENTS.state)!
      .call(null, { payload: { ...STATUS, state: 'playing', trackGeneration: 1 } });
    expect(seen).toEqual(['play']);
  });

  it('turns a progress tick into timeupdate, and a new length into loadedmetadata once', async () => {
    const controller = await started();
    const times: number[] = [];
    const durations: number[] = [];
    controller.onTimeUpdate((t) => times.push(t));
    controller.onLoadedMetadata((d) => durations.push(d));
    const progress = listeners().get(ENGINE_EVENTS.progress)!;

    progress({ payload: { positionSeconds: 1.5, durationSeconds: 200, trackGeneration: 1 } });
    progress({ payload: { positionSeconds: 3, durationSeconds: 200, trackGeneration: 1 } });

    expect(times).toEqual([1.5, 3]);
    expect(durations).toEqual([200]);
    expect(controller.currentTime).toBe(3);
  });

  it('never reports a length for a stream that declares none', async () => {
    const controller = await started();
    const durations: number[] = [];
    controller.onLoadedMetadata((d) => durations.push(d));
    const progress = listeners().get(ENGINE_EVENTS.progress)!;

    progress({ payload: { positionSeconds: 30, durationSeconds: null, trackGeneration: 1 } });
    progress({ payload: { positionSeconds: 60, durationSeconds: 0, trackGeneration: 1 } });

    expect(durations).toEqual([]);
    expect(controller.duration).toBe(0);
    expect(controller.currentTime).toBe(60);
  });

  it('announces a track change once, whichever event carries the generation first', async () => {
    const controller = await started();
    const changes: number[] = [];
    controller.onTrackChange((generation) => changes.push(generation));
    const change = listeners().get(ENGINE_EVENTS.trackChange)!;
    const progress = listeners().get(ENGINE_EVENTS.progress)!;

    // The seam reports it, and the very next progress tick repeats it.
    change({ payload: { trackGeneration: 1, durationSeconds: 100 } });
    progress({ payload: { positionSeconds: 0, durationSeconds: 100, trackGeneration: 1 } });
    // A reset to 0 is what a stop looks like, not a new track: the counter is
    // monotonic, so a value that did not advance is never a change.
    change({ payload: { trackGeneration: 0, durationSeconds: 100 } });
    change({ payload: { trackGeneration: 2, durationSeconds: 90 } });

    expect(changes).toEqual([1, 2]);
    expect(controller.trackGeneration).toBe(2);
  });

  it('does not announce the generation move a load itself made', async () => {
    const controller = await started();
    const changes: number[] = [];
    controller.onTrackChange((generation) => changes.push(generation));
    const change = listeners().get(ENGINE_EVENTS.trackChange)!;

    controller.setSrc('/rest/stream?id=1');
    await controller.play();

    // The engine bumps its counter for an explicit load exactly as it does for a
    // seam (`fetch_add` in its `Load` arm) and the reporter sees only atomics. The
    // player reads this event as "the engine joined a track by itself", moves the
    // queue pointer and opens a scrobble session for the successor — so over a
    // load it shows the *next* track's title over the one that is playing.
    change({ payload: { trackGeneration: 1, durationSeconds: 180 } });
    expect(changes).toEqual([]);

    // The next move is the engine's own: a seam, announced.
    change({ payload: { trackGeneration: 2, durationSeconds: 90 } });
    expect(changes).toEqual([2]);
  });

  it('drops the expectation when the load fails, so the next seam still announces', async () => {
    const controller = await started();
    const changes: number[] = [];
    controller.onTrackChange((generation) => changes.push(generation));
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === ENGINE_COMMANDS.load) throw { type: 'Network', message: 'nope' };
      return undefined;
    });
    const change = listeners().get(ENGINE_EVENTS.trackChange)!;

    controller.setSrc('/rest/stream?id=1');
    await controller.play();

    // A refused load never reached the bump, so generation 1 is the engine's own
    // move — and an expectation left behind would swallow it silently.
    change({ payload: { trackGeneration: 1, durationSeconds: 180 } });
    expect(changes).toEqual([1]);
  });

  it('reports an underrun as a stall, once per new underrun', async () => {
    const controller = await started();
    const stalls: number[] = [];
    controller.onStalled(() => stalls.push(1));
    const state = listeners().get(ENGINE_EVENTS.state)!;
    const payload = (underruns: number) => ({
      payload: { ...STATUS, state: 'playing', underruns, trackGeneration: 1 },
    });

    state(payload(0));
    state(payload(1));
    state(payload(1));
    state(payload(2));

    expect(stalls).toHaveLength(2);
  });

  it('reports a drop out of playing, but never a load failure the command already reported', async () => {
    const controller = await started();
    const errors: string[] = [];
    controller.onError((m) => errors.push(m));
    const state = listeners().get(ENGINE_EVENTS.state)!;
    const payload = (value: string) => ({
      payload: { ...STATUS, state: value, trackGeneration: 1 },
    });

    // A load that failed: the rejection carried the structured cause and the
    // classifier's bucket, so the state change must stay quiet or the player
    // would retry (and then skip) twice.
    state(payload('ready'));
    state(payload('failed'));
    expect(errors).toEqual([]);

    // A drop *out of playing* only ever arrives here.
    state(payload('playing'));
    state(payload('failed'));
    state(payload('failed'));
    expect(errors).toEqual(['The audio engine stopped playing']);
  });

  it('forwards audio-ended', async () => {
    const controller = await started();
    const ended: number[] = [];
    controller.onEnded(() => ended.push(1));

    listeners().get(ENGINE_EVENTS.ended)!.call(null, { payload: null });
    expect(ended).toHaveLength(1);
  });
});

describe('RustAudioController controls', () => {
  it('clamps volume into 0..1 and ignores nonsense', async () => {
    const controller = await started();
    mockInvoke.mockClear();

    controller.setVolume(1.7);
    controller.setVolume(Number.NaN);
    controller.setVolume(-2);

    expect(mockInvoke.mock.calls).toEqual([
      [ENGINE_COMMANDS.setVolume, { volume: 1 }],
      [ENGINE_COMMANDS.setVolume, { volume: 0 }],
    ]);
    expect(controller.volume).toBe(0);
  });

  it('seeks in seconds and ignores a value the engine could not hold', async () => {
    const controller = await started();
    mockInvoke.mockClear();

    controller.seek(12.5);
    controller.seek(-1);
    controller.seek(Number.NaN);

    expect(mockInvoke.mock.calls).toEqual([[ENGINE_COMMANDS.seek, { seconds: 12.5 }]]);
    expect(controller.currentTime).toBe(12.5);
  });

  it('accepts a playback rate without sending one: there is no command for it', () => {
    const controller = new RustAudioController();
    mockInvoke.mockClear();
    controller.setPlaybackRate(2);
    expect(mockInvoke).not.toHaveBeenCalled();
  });

  it('sends the ten EQ bands as dB', async () => {
    const controller = await started();
    mockInvoke.mockClear();
    const bands = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10];

    controller.setEqBands(bands);
    expect(mockInvoke).toHaveBeenCalledWith(ENGINE_COMMANDS.setEqBands, { gainsDb: bands });
  });

  it('carries the ReplayGain decision into the next load and the next queue', async () => {
    const controller = await started();
    controller.setReplayGain({ gainDb: -6.0206, preampDb: 1, peak: 0.9, preventClip: true });
    mockInvoke.mockClear();

    // The queued track's own decision, which is *not* the playing track's: the
    // engine opens the next stream at queue time, so the caller owns this.
    const nextSettings = { gainDb: -2.5, preampDb: 0, peak: null, preventClip: true };

    controller.setSrc('/rest/stream?id=5');
    await controller.play();
    await controller.queueNext('/rest/stream?id=6', 'crossfade', 2, nextSettings);

    const settings = { gainDb: -6.0206, preampDb: 1, peak: 0.9, preventClip: true };
    expect(mockInvoke).toHaveBeenCalledWith(ENGINE_COMMANDS.load, {
      url: '/rest/stream?id=5',
      replayGain: settings,
    });
    expect(mockInvoke).toHaveBeenCalledWith(ENGINE_COMMANDS.queueNext, {
      url: '/rest/stream?id=6',
      replayGain: nextSettings,
      transition: 'crossfade',
      crossfadeSeconds: 2,
    });
  });

  it('reports the gain of the track that is coming, at queue time', async () => {
    const controller = await started();
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === ENGINE_COMMANDS.queueNext) return { ...TRACK, gainDb: -1.5 };
      return undefined;
    });
    const gains: number[] = [];
    controller.onGainApplied((g) => gains.push(g));

    await controller.queueNext('/rest/stream?id=7', 'gapless', 0, { ...NO_REPLAY_GAIN });

    expect(gains).toEqual([-1.5]);
  });

  it('propagates a queue refusal, so the caller can fall back', async () => {
    const controller = await started();
    mockInvoke.mockRejectedValueOnce({ type: 'Network', message: 'audio fetch failed' });

    await expect(
      controller.queueNext('/rest/stream?id=8', 'gapless', 0, { ...NO_REPLAY_GAIN }),
    ).rejects.toEqual({
      type: 'Network',
      message: 'audio fetch failed',
    });
  });

  it('clears a queued next and reads status on demand', async () => {
    const controller = await started();
    mockInvoke.mockClear();

    await controller.clearNext();
    const status = await controller.status();

    expect(mockInvoke).toHaveBeenNthCalledWith(1, ENGINE_COMMANDS.clearNext);
    expect(mockInvoke).toHaveBeenNthCalledWith(2, ENGINE_COMMANDS.status);
    expect(status.underruns).toBe(0);
  });

  it('never reports a buffered range, and still hands back a real unsubscriber', async () => {
    const controller = await started();
    const ranges: unknown[] = [];
    const off = controller.onProgress((r) => ranges.push(r));

    // The engine's ring is device samples, not a downloaded file, so there is no
    // byte range and no event that could supply one.
    listeners()
      .get(ENGINE_EVENTS.progress)!
      .call(null, { payload: { positionSeconds: 5, durationSeconds: 10, trackGeneration: 1 } });

    expect(ranges).toEqual([]);
    expect(() => off()).not.toThrow();
  });
});

describe('RustAudioController dispose', () => {
  it('unsubscribes and gives the device back', async () => {
    const controller = await started();
    mockInvoke.mockClear();

    controller.dispose();

    expect(mockUnlisten).toHaveBeenCalledTimes(4);
    expect(mockInvoke).toHaveBeenCalledWith(ENGINE_COMMANDS.shutdown);
  });

  it('never shuts down an engine it did not start', () => {
    const controller = new RustAudioController();
    controller.dispose();

    expect(mockInvoke).not.toHaveBeenCalled();
    expect(mockUnlisten).not.toHaveBeenCalled();
  });

  it('drops the player callbacks, so a dead controller cannot write state', async () => {
    const controller = await started();
    const times: number[] = [];
    controller.onTimeUpdate((t) => times.push(t));
    controller.dispose();

    // The listeners are gone from the event hub, and the (already delivered)
    // handler map is empty: the controller's own callbacks were released.
    expect(() =>
      listeners()
        .get(ENGINE_EVENTS.progress)!
        .call(null, { payload: { positionSeconds: 1, durationSeconds: 2, trackGeneration: 1 } }),
    ).not.toThrow();
    expect(times).toEqual([]);
  });
});
