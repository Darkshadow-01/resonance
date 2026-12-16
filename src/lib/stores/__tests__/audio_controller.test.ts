import { describe, it, expect, beforeEach, vi } from 'vitest';

/**
 * Contract tests for NativeAudioController — the controller selected on
 * mobile/native (see src/routes/+layout.svelte). The plugin
 * (`tauri-plugin-native-audio-api` v1.0.5) exposes setRate but NO volume API,
 * so the controller must advertise that honestly instead of silently no-op'ing.
 */
const plugin = vi.hoisted(() => ({
  initialize: vi.fn(async () => {}),
  setSource: vi.fn(async (_args: { src: string }) => {}),
  // Runtime shape (ticket 46): addPluginListener resolves a PluginListener
  // object with .unregister(), NOT the () => void the plugin's .d.ts declares.
  addStateListener: vi.fn(async (_cb: unknown) => ({ unregister: vi.fn(async () => {}) })),
  play: vi.fn(async () => {}),
  pause: vi.fn(async () => {}),
  seekTo: vi.fn(async (_t: number) => {}),
  setRate: vi.fn(async (_r: number) => {}),
}));

vi.mock('tauri-plugin-native-audio-api', () => plugin);

import { NativeAudioController, HtmlAudioController } from '../audio_controller';

describe('HtmlAudioController capabilities', () => {
  it('advertises both controls (the element implements them natively)', () => {
    const el = {} as HTMLAudioElement;
    const c = new HtmlAudioController(el);
    expect(c.supportsVolume).toBe(true);
    expect(c.supportsPlaybackRate).toBe(true);
  });
});

/**
 * Ticket 22 — the HTML5 setters must actually write the element, clamped so
 * an out-of-range value can't throw out of the sync `void` contract (the
 * spec's volume setter throws IndexSizeError outside [0, 1]; the rate setter
 * throws NotSupportedError for infinite rates).
 */
describe('HtmlAudioController volume/rate (ticket 22)', () => {
  it('setVolume writes the element and clamps into [0, 1]', () => {
    const el = { volume: 1 } as HTMLAudioElement;
    const c = new HtmlAudioController(el);

    c.setVolume(0.7);
    expect(el.volume).toBe(0.7);
    c.setVolume(1.5); // would throw IndexSizeError unclamped
    expect(el.volume).toBe(1);
    c.setVolume(-0.3);
    expect(el.volume).toBe(0);
  });

  it('setVolume ignores non-finite input instead of writing NaN', () => {
    const el = { volume: 0.5 } as HTMLAudioElement;
    const c = new HtmlAudioController(el);

    c.setVolume(Number.NaN);
    expect(el.volume).toBe(0.5);
  });

  it('setPlaybackRate writes the element, clamped to a sane range', () => {
    const el = { playbackRate: 1 } as HTMLAudioElement;
    const c = new HtmlAudioController(el);

    c.setPlaybackRate(1.5);
    expect(el.playbackRate).toBe(1.5);
    c.setPlaybackRate(99);
    expect(el.playbackRate).toBe(4);
    c.setPlaybackRate(0.01);
    expect(el.playbackRate).toBe(0.25);
    c.setPlaybackRate(Number.POSITIVE_INFINITY);
    expect(el.playbackRate).toBe(0.25); // non-finite → ignored, keeps last
  });

  it('setPlaybackRate catches a throwing setter instead of bubbling into the player', () => {
    const el = {} as HTMLAudioElement;
    Object.defineProperty(el, 'playbackRate', {
      get: () => 1,
      set: () => {
        throw new DOMException('The given rate is not supported', 'NotSupportedError');
      },
    });
    const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {});
    const c = new HtmlAudioController(el);

    expect(() => c.setPlaybackRate(1.5)).not.toThrow();
    expect(errSpy).toHaveBeenCalledWith('setPlaybackRate failed:', 'The given rate is not supported');
    errSpy.mockRestore();
  });
});

describe('NativeAudioController', () => {
  let ctrl: NativeAudioController;
  let errors: string[];

  beforeEach(() => {
    vi.clearAllMocks();
    ctrl = new NativeAudioController();
    errors = [];
    ctrl.onError((m) => errors.push(m));
  });

  it('advertises no volume support and playback-rate support', () => {
    expect(ctrl.supportsVolume).toBe(false);
    expect(ctrl.supportsPlaybackRate).toBe(true);
  });

  it('setPlaybackRate forwards to the plugin setRate command', async () => {
    ctrl.setPlaybackRate(1.5);
    await vi.waitFor(() => expect(plugin.setRate).toHaveBeenCalledWith(1.5));
  });

  it('setPlaybackRate failure is logged, never thrown (fire-and-forget contract)', async () => {
    plugin.setRate.mockRejectedValueOnce(new Error('rate rejected'));
    const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {});

    expect(() => ctrl.setPlaybackRate(2)).not.toThrow();
    await vi.waitFor(() =>
      expect(errSpy).toHaveBeenCalledWith('setPlaybackRate failed:', expect.any(String)),
    );
    errSpy.mockRestore();
  });

  it('setVolume touches nothing on the plugin and surfaces the gap via supportsVolume', () => {
    // The plugin's real surface (dist-js/index.d.ts: initialize/setSource/
    // play/pause/seekTo/setRate/getState/checkpoint/dispose/listener) has NO
    // volume command — and the mock mirrors it. So the honest contract is:
    // no plugin call is attempted (no silent reach into a missing API), and
    // the limitation is advertised to callers instead.
    expect('setVolume' in plugin).toBe(false);
    expect(ctrl.supportsVolume).toBe(false);

    ctrl.setVolume(0.7);

    expect(ctrl.volume).toBe(0.7);
    for (const fn of Object.values(plugin)) expect(fn).not.toHaveBeenCalled();
  });

  it('setVolume clamps the tracked request into [0, 1]', () => {
    ctrl.setVolume(5);
    expect(ctrl.volume).toBe(1);
    ctrl.setVolume(-2);
    expect(ctrl.volume).toBe(0);
  });

  it('setSrc failure emits a redacted error event instead of dead-ending silently', async () => {
    plugin.setSource.mockRejectedValueOnce(
      new Error('denied u=alice&t=abc123&password=hunter2'),
    );
    const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {});

    await ctrl.setSrc('https://example.com/stream');

    expect(errors).toHaveLength(1);
    expect(errors[0]).toContain('[redacted]');
    expect(errors[0]).not.toContain('alice');
    expect(errors[0]).not.toContain('hunter2');
    errSpy.mockRestore();
  });

  it('play() rethrows so callers can attach .catch(logPlaybackError)', async () => {
    plugin.play.mockRejectedValueOnce(new Error('no audio device'));
    await expect(ctrl.play()).rejects.toThrow('no audio device');
  });

  it('pause() never rejects even when the plugin call fails', async () => {
    plugin.pause.mockRejectedValueOnce(new Error('pause broke'));
    const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {});

    await expect(ctrl.pause()).resolves.toBeUndefined();
    expect(errSpy).toHaveBeenCalledWith('pause failed:', 'pause broke');
    errSpy.mockRestore();
  });

  it('seek() never rejects even when the plugin call fails', async () => {
    plugin.seekTo.mockRejectedValueOnce(new Error('seek broke'));
    const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {});

    await expect(ctrl.seek(42)).resolves.toBeUndefined();
    expect(errSpy).toHaveBeenCalledWith('seek failed:', 'seek broke');
    errSpy.mockRestore();
  });

  it('setSrc success wires a state listener that drives the event callbacks', async () => {
    let stateCb: ((s: unknown) => void) | null = null;
    plugin.addStateListener.mockImplementationOnce(async (cb: (s: unknown) => void) => {
      stateCb = cb;
      return { unregister: vi.fn(async () => {}) };
    });
    const times: number[] = [];
    const durations: number[] = [];
    const plays: number[] = [];
    ctrl.onTimeUpdate((t) => times.push(t));
    ctrl.onLoadedMetadata((d) => durations.push(d));
    ctrl.onPlay(() => plays.push(1));

    await ctrl.setSrc('https://example.com/stream');
    expect(stateCb).not.toBeNull();
    stateCb!({ progress: 12.5, duration: 240, isPlaying: true });

    expect(times).toEqual([12.5]);
    expect(durations).toEqual([240]);
    expect(plays).toEqual([1]);
    expect(ctrl.currentTime).toBe(12.5);
    expect(ctrl.duration).toBe(240);
    expect(ctrl.paused).toBe(false);
  });

  it('onProgress returns a working unsubscriber even though buffered never fires', () => {
    const unsub = ctrl.onProgress(() => {});
    expect(typeof unsub).toBe('function');
    expect(() => unsub()).not.toThrow();
  });

  /**
   * Ticket 46 — the runtime returns a PluginListener OBJECT (.unregister()),
   * not the () => void the plugin's .d.ts declares. Calling the object made
   * the second setSrc throw TypeError, which setSrc's catch turned into an
   * error event: every track change on the phone layout failed.
   */
  describe('listener handle normalization (ticket 46)', () => {
    it('second setSrc unregisters the first listener instead of throwing', async () => {
      const order: string[] = [];
      const handles = [
        { unregister: vi.fn(async () => void order.push('unregister-1')) },
        { unregister: vi.fn(async () => void order.push('unregister-2')) },
      ];
      // Queued Once implementations: consumed per call, never leak into the
      // next test (clearAllMocks does not reset a permanent mockImplementation).
      plugin.addStateListener
        .mockImplementationOnce(async () => {
          order.push('register-1');
          return handles[0];
        })
        .mockImplementationOnce(async () => {
          order.push('register-2');
          return handles[1];
        });

      await ctrl.setSrc('https://example.com/one');
      await ctrl.setSrc('https://example.com/two');

      expect(errors).toEqual([]); // no 'error' emission — the old TypeError
      expect(handles[0].unregister).toHaveBeenCalledTimes(1);
      expect(handles[1].unregister).not.toHaveBeenCalled();
      // Old listener released BEFORE the new one is registered.
      expect(order).toEqual(['register-1', 'unregister-1', 'register-2']);
    });

    it('still accepts the function shape the plugin .d.ts declares', async () => {
      const unlisten = vi.fn();
      plugin.addStateListener.mockImplementationOnce(async () => unlisten);

      await ctrl.setSrc('https://example.com/declared-shape');
      await ctrl.setSrc('https://example.com/declared-shape-again');

      expect(errors).toEqual([]);
      expect(unlisten).toHaveBeenCalledTimes(1);
    });

    it('dispose releases the registered listener and is idempotent', async () => {
      const handle = { unregister: vi.fn(async () => {}) };
      plugin.addStateListener.mockImplementationOnce(async () => handle);

      await ctrl.setSrc('https://example.com/stream');
      ctrl.dispose();
      ctrl.dispose();

      expect(handle.unregister).toHaveBeenCalledTimes(1);
    });
  });
});

describe('HtmlAudioController media error probing (slice 14)', () => {
  // WebKitGTK maps a stream fetch that never answered (server down, refused,
  // timed out) onto MEDIA_ERR_SRC_NOT_SUPPORTED — code 4, the same as a real
  // decode failure. The controller probes the URL so the player can hold the
  // queue on an outage instead of skipping the track as "unsupported".
  // Node env: fake element, no DOM (matches this file's harness).
  function mediaEl(code: number, src = 'http://srv/stream') {
    let errorCb: (() => void) | null = null;
    const el = {
      error: { code },
      currentSrc: src,
      addEventListener: (type: string, cb: () => void) => {
        if (type === 'error') errorCb = cb;
      },
      removeEventListener: () => {},
    } as unknown as HTMLAudioElement;
    return { el, fire: () => errorCb?.() };
  }

  it('reports an unanswered stream URL as Stream unreachable (outage, not format)', async () => {
    const { el, fire } = mediaEl(4);
    const msgs: string[] = [];
    new HtmlAudioController(el).onError((m) => msgs.push(m));
    const fetchSpy = vi.spyOn(globalThis, 'fetch').mockRejectedValue(new TypeError('refused'));

    fire();

    await vi.waitFor(() => expect(msgs).toEqual(['Stream unreachable']));
    expect(fetchSpy).toHaveBeenCalledWith(
      'http://srv/stream',
      expect.objectContaining({ method: 'HEAD', mode: 'no-cors' }),
    );
    fetchSpy.mockRestore();
  });

  it('keeps the honest unsupported reading when the server answers the probe', async () => {
    const { el, fire } = mediaEl(4);
    const msgs: string[] = [];
    new HtmlAudioController(el).onError((m) => msgs.push(m));
    const fetchSpy = vi.spyOn(globalThis, 'fetch').mockResolvedValue({} as Response);

    fire();

    await vi.waitFor(() => expect(msgs).toEqual(['Media error 4']));
    fetchSpy.mockRestore();
  });

  it('never probes deterministic decode failures (code 3)', () => {
    const { el, fire } = mediaEl(3);
    const msgs: string[] = [];
    new HtmlAudioController(el).onError((m) => msgs.push(m));
    const fetchSpy = vi.spyOn(globalThis, 'fetch');

    fire();

    expect(msgs).toEqual(['Media error 3']);
    expect(fetchSpy).not.toHaveBeenCalled();
    fetchSpy.mockRestore();
  });
});
