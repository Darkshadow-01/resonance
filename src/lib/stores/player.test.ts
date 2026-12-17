import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
}));

// The native player pulls the plugin in dynamically; replace it wholesale so
// NativeAudioController can be constructed and observed in Node. The listener
// handle mirrors the RUNTIME shape — a PluginListener object (ticket 46).
vi.mock('tauri-plugin-native-audio-api', () => ({
  initialize: vi.fn(async () => {}),
  setSource: vi.fn(async () => {}),
  addStateListener: vi.fn(async () => ({ unregister: vi.fn(async () => {}) })),
  play: vi.fn(async () => {}),
  pause: vi.fn(async () => {}),
  seekTo: vi.fn(async () => {}),
  setRate: vi.fn(async () => {}),
}));

// The queue lives in Rust now (ADR-0011): the webview asks the shell, and
// the shell asks the core. The vitest process cannot call Rust, so the
// commands are stood in for — and the end-to-end suite, which drives the real
// shell, is where the wiring itself is proved.
const { fakeQueueApi } = await vi.hoisted(async () => {
  const { FakeQueueApi } = await import('./__tests__/fake_queue');
  return { fakeQueueApi: new FakeQueueApi() };
});

vi.mock('$lib/services/queue', () => ({
  queueState: () => fakeQueueApi.state(),
  queuePlayTrack: (track: unknown, tracks: unknown) =>
    fakeQueueApi.playTrack(track as never, tracks as never),
  queueNext: () => fakeQueueApi.next(),
  queuePrevious: () => fakeQueueApi.previous(),
  queueToggleShuffle: () => fakeQueueApi.toggleShuffle(),
  queueToggleRepeat: () => fakeQueueApi.toggleRepeat(),
  queueRemove: (index: number) => fakeQueueApi.remove(index),
  queueAdd: (track: unknown) => fakeQueueApi.add(track as never),
  queueJumpTo: (index: number) => fakeQueueApi.jumpTo(index),
  queueMove: (from: number, to: number) => fakeQueueApi.move(from, to),
  queueClear: () => fakeQueueApi.clear(),
  queueRestore: (
    tracks: unknown,
    index: number,
    shuffle: boolean,
    repeat: never,
  ) => fakeQueueApi.restore(tracks as never, index, shuffle, repeat),
}));

const mockShowToast = vi.hoisted(() => vi.fn());
vi.mock('./toast.svelte', () => ({
  toast: { showToast: mockShowToast },
}));

// Reauth hands off to the sign-in route (ticket 19); capture the funnel.
const mockGoto = vi.hoisted(() => vi.fn());
vi.mock('$app/navigation', () => ({ goto: mockGoto }));

// MPRIS is IPC the runner has no opinion about: capture the funnel instead.
const mockReportPlayback = vi.hoisted(() => vi.fn());
const mockOnMediaCommand = vi.hoisted(() => vi.fn());
vi.mock('../services/mpris', () => ({
  reportPlayback: mockReportPlayback,
  onMediaCommand: mockOnMediaCommand,
}));

const lsStore: Record<string, string> = {};
vi.stubGlobal('localStorage', {
  getItem: (key: string) => lsStore[key] ?? null,
  setItem: (key: string, value: string) => {
    lsStore[key] = value;
  },
  removeItem: (key: string) => {
    delete lsStore[key];
  },
  clear: () => {
    for (const k of Object.keys(lsStore)) delete lsStore[k];
  },
});

import { PlayerStore, createDefaultRouter } from './player.svelte';
import { NativeAudioController, type AudioController } from './audio_controller';
import type { EngineReplayGain } from '../services/replaygain';
import { QueueClient } from './queue_client';
import { FakeQueueApi } from './__tests__/fake_queue';
import type { QueuedTrack } from '../services/queue';
import type { TrackRow, QueueState } from '../services/types';
import type { PlaybackDecision } from '../services/playback_errors';
import type { MediaCommand } from '../services/mpris';
import { invoke } from '@tauri-apps/api/core';
import * as nativeAudio from 'tauri-plugin-native-audio-api';
import { auth } from './auth.svelte';

/** The core's scrobble threshold, as a fixture — vitest cannot call Rust. */
function coreScrobbleThreshold(args: unknown): number | null {
  const duration = (args as { duration?: number } | undefined)?.duration ?? 0;
  return Number.isFinite(duration) && duration > 30 ? Math.min(duration * 0.5, 240) : null;
}

function makeTrack(overrides: Partial<TrackRow> = {}): TrackRow {
  return {
    id: 'track-1',
    title: 'Test Song',
    album: 'Test Album',
    artist: 'Test Artist',
    track: 1,
    year: 2024,
    genre: 'Rock',
    cover_art: null,
    size: 1024,
    duration: 180,
    bit_rate: 320,
    path: null,
    album_id: 'album-1',
    artist_id: 'artist-1',
    starred: null,
    ...overrides,
  };
}

class FakePlaybackRouter {
  resolveSourceCalls: TrackRow[] = [];
  resolvedUrl = 'http://fake/stream';
  resolvedIsLocal = false;

  async resolveSource(track: TrackRow): Promise<{ url: string; isLocal: boolean }> {
    this.resolveSourceCalls.push(track);
    return { url: this.resolvedUrl, isLocal: this.resolvedIsLocal };
  }

  toQueuedTrack(track: TrackRow): QueuedTrack {
    return {
      id: track.id,
      url: this.resolvedUrl,
      title: track.title,
      artist: track.artist ?? '',
      duration: track.duration,
      cover_art: track.cover_art,
      starred: track.starred,
    };
  }
}

class MockAudioController implements AudioController {
  src = '';
  lastVolume = 1;
  lastPlaybackRate = 1;
  supportsVolume: boolean;
  supportsPlaybackRate: boolean;
  seekCalls: number[] = [];
  volumeCalls: number[] = [];
  playbackRateCalls: number[] = [];
  /** Ticket 46 — counts releases requested by a backend swap. */
  disposeCalls = 0;
  private _failNextPlay = false;
  private _failAllPlay = false;
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  private listeners: Record<string, ((...args: any[]) => void)[]> = {};

  constructor(
    opts: {
      supportsVolume?: boolean;
      supportsPlaybackRate?: boolean;
      /** Every `play()` rejects — drives the retry-then-skip failure path. */
      failAllPlay?: boolean;
    } = {},
  ) {
    this.supportsVolume = opts.supportsVolume ?? true;
    this.supportsPlaybackRate = opts.supportsPlaybackRate ?? true;
    this._failAllPlay = opts.failAllPlay ?? false;
  }

  setSrc(url: string) {
    this.src = url;
  }

  async play() {
    if (this._failNextPlay) {
      this._failNextPlay = false;
      throw new Error('play failed');
    }
    if (this._failAllPlay) throw new Error('play failed');
  }

  /** Make the next `play()` reject once (handoff-failure tests). */
  failNextPlayOnce() {
    this._failNextPlay = true;
  }

  pause() {}

  dispose() {
    this.disposeCalls++;
  }

  seek(time: number) {
    this.seekCalls.push(time);
  }

  setVolume(vol: number) {
    this.lastVolume = vol;
    this.volumeCalls.push(vol);
  }

  setPlaybackRate(rate: number) {
    this.lastPlaybackRate = rate;
    this.playbackRateCalls.push(rate);
  }

  onTimeUpdate(cb: (time: number) => void) {
    this.listeners.timeUpdate = this.listeners.timeUpdate || [];
    this.listeners.timeUpdate.push(cb);
    return () => {};
  }

  onLoadedMetadata(cb: (duration: number) => void) {
    this.listeners.loadedMetadata = this.listeners.loadedMetadata || [];
    this.listeners.loadedMetadata.push(cb);
    return () => {};
  }

  onPlay(cb: () => void) {
    this.listeners.play = this.listeners.play || [];
    this.listeners.play.push(cb);
    return () => {};
  }

  onPause(cb: () => void) {
    this.listeners.pause = this.listeners.pause || [];
    this.listeners.pause.push(cb);
    return () => {};
  }

  onEnded(cb: () => void) {
    this.listeners.ended = this.listeners.ended || [];
    this.listeners.ended.push(cb);
    return () => {};
  }

  onProgress(cb: (buffered: import('./audio_controller').BufferedRange[]) => void) {
    this.listeners.progress = this.listeners.progress || [];
    this.listeners.progress.push(cb);
    return () => {};
  }

  onError(cb: (message: string) => void) {
    this.listeners.error = this.listeners.error || [];
    this.listeners.error.push(cb);
    return () => {};
  }

  onStalled(cb: () => void) {
    this.listeners.stalled = this.listeners.stalled || [];
    this.listeners.stalled.push(cb);
    return () => {};
  }

  get currentTime() {
    return 0;
  }

  get duration() {
    return 0;
  }

  get paused() {
    return true;
  }

  emitEnded() {
    this.listeners.ended?.forEach((cb) => cb());
  }

  emitProgress(buffered: import('./audio_controller').BufferedRange[]) {
    this.listeners.progress?.forEach((cb) => cb(buffered));
  }

  emitError(message = 'Media error') {
    this.listeners.error?.forEach((cb) => cb(message));
  }

  emitStalled() {
    this.listeners.stalled?.forEach((cb) => cb());
  }

  emitTimeUpdate(time: number) {
    this.listeners.timeUpdate?.forEach((cb) => cb(time));
  }

  emitLoadedMetadata(duration: number) {
    this.listeners.loadedMetadata?.forEach((cb) => cb(duration));
  }

  emitPlay() {
    this.listeners.play?.forEach((cb) => cb());
  }
}

describe('createDefaultRouter', () => {
  it('produces remote stream URL when authenticated', async () => {
    const authStore = {
      serverUrl: 'https://music.example.com',
      username: 'user',
      token: 'tok123',
      salt: 'salt456',
    };
    const downloadStore = { getFilePath: () => null };
    const router = createDefaultRouter(authStore, downloadStore);

    const result = await router.resolveSource(makeTrack({ id: 't1' }));

    expect(result.isLocal).toBe(false);
    expect(result.url).toContain('https://music.example.com/rest/stream');
    expect(result.url).toContain('id=t1');
    expect(result.url).toContain('u=user');
    expect(result.url).toContain('t=tok123');
    expect(result.url).toContain('s=salt456');
  });

  it('produces file:// URL for downloaded track', async () => {
    const authStore = {
      serverUrl: 'https://music.example.com',
      username: 'user',
      token: 'tok',
      salt: 'salt',
    };
    const downloadStore = { getFilePath: () => '/downloads/t1.mp3' };
    const router = createDefaultRouter(authStore, downloadStore);

    const result = await router.resolveSource(makeTrack({ id: 't1' }));

    expect(result.isLocal).toBe(true);
    expect(result.url).toBe('file:///downloads/t1.mp3');
  });

  it('returns empty URL when authentication is missing', async () => {
    const authStore = { serverUrl: '', username: '', token: '', salt: '' };
    const downloadStore = { getFilePath: () => null };
    const router = createDefaultRouter(authStore, downloadStore);

    const result = await router.resolveSource(makeTrack({ id: 't1' }));

    expect(result.url).toBe('');
    expect(result.isLocal).toBe(false);
  });

  it('falls back to remote when local file is missing', async () => {
    const authStore = {
      serverUrl: 'https://music.example.com',
      username: 'user',
      token: 'tok',
      salt: 'salt',
    };
    const downloadStore = { getFilePath: () => null };
    const router = createDefaultRouter(authStore, downloadStore);

    const result = await router.resolveSource(makeTrack({ id: 't1' }));

    expect(result.isLocal).toBe(false);
    expect(result.url).toContain('stream');
  });

  it('toQueuedTrack preserves track fields', () => {
    const authStore = {
      serverUrl: 'https://music.example.com',
      username: 'user',
      token: 'tok',
      salt: 'salt',
    };
    const downloadStore = { getFilePath: () => null };
    const router = createDefaultRouter(authStore, downloadStore);

    const track = makeTrack({
      id: 't42',
      title: 'My Song',
      artist: 'Artist',
      duration: 200,
      cover_art: 'art.jpg',
      starred: '2024-01-01',
    });
    const queued = router.toQueuedTrack(track);

    expect(queued.id).toBe('t42');
    expect(queued.title).toBe('My Song');
    expect(queued.artist).toBe('Artist');
    expect(queued.duration).toBe(200);
    expect(queued.cover_art).toBe('art.jpg');
    expect(queued.starred).toBe('2024-01-01');
    // The queued track carries no URL: the queue lives in the core, and a
    // queue that carried a URL would carry a credential with it (ADR-0011).
    expect((queued as { url?: string }).url).toBeUndefined();
  });

  it('resolveSource returns empty URL when unauthenticated', async () => {
    const authStore = { serverUrl: '', username: '', token: '', salt: '' };
    const downloadStore = { getFilePath: () => null };
    const router = createDefaultRouter(authStore, downloadStore);

    const { url } = await router.resolveSource(makeTrack({ id: 't1' }));

    expect(url).toBe('');
  });

  // --- format/bitrate exclusivity (ticket 20): `format=raw` makes a Subsonic
  // server ignore `maxBitRate`, so the fallback URL may carry one or the other,
  // never both. (Inside Tauri only `maxBitRate` rides along — see below — and
  // Rust writes the matching rule when it mints.)
  it('fallback at original quality sends format=raw and no maxBitRate', async () => {
    localStorage.clear();
    const authStore = {
      serverUrl: 'https://music.example.com',
      username: 'user',
      token: 'tok123',
      salt: 'salt456',
    };
    const router = createDefaultRouter(authStore, { getFilePath: () => null });

    const { url } = await router.resolveSource(makeTrack({ id: 't1' }));

    expect(url).toContain('format=raw');
    expect(url).not.toContain('maxBitRate');
    expect(url).toContain('id=t1');
  });

  it('fallback at 320 kbps sends maxBitRate only — never with format=raw', async () => {
    localStorage.clear();
    localStorage.setItem('resonance.max_bitrate', '320');
    const authStore = {
      serverUrl: 'https://music.example.com',
      username: 'user',
      token: 'tok123',
      salt: 'salt456',
    };
    const router = createDefaultRouter(authStore, { getFilePath: () => null });

    const { url } = await router.resolveSource(makeTrack({ id: 't1' }));

    expect(url).toContain('maxBitRate=320');
    expect(url).not.toContain('format=raw');
    localStorage.clear();
  });

  // --- credential-free protocol (ticket 01): inside Tauri the webview only
  // ever holds `stream://localhost/<id>`; Rust re-parses it, takes the host
  // from AuthState and signs the upstream request itself.
  describe('stream:// protocol URLs (Tauri)', () => {
    const authStore = {
      serverUrl: 'https://music.example.com',
      username: 'user',
      token: 'tok123',
      salt: 'salt456',
    };
    const downloadStore = { getFilePath: () => null };
    const g = globalThis as unknown as { window?: unknown };
    const originalWindow = g.window;

    beforeEach(() => {
      localStorage.clear();
      g.window = { __TAURI_INTERNALS__: {} };
    });

    afterEach(() => {
      if (originalWindow === undefined) delete g.window;
      else g.window = originalWindow;
    });

    it('resolveSource returns a credential-free stream:// URL', async () => {
      const router = createDefaultRouter(authStore, downloadStore);

      const { url, isLocal } = await router.resolveSource(makeTrack({ id: 't1' }));

      expect(isLocal).toBe(false);
      expect(url).toBe('stream://localhost/t1');
      // No Subsonic credentials anywhere in the URL the webview will load.
      expect(url).not.toMatch(/[?&][uts]=/);
      expect(url).not.toContain('tok123');
      expect(url).not.toContain('salt456');
    });

    it('resolveSource returns a credential-free stream:// URL', async () => {
      const router = createDefaultRouter(authStore, downloadStore);

      const { url } = await router.resolveSource(makeTrack({ id: 't1' }));

      expect(url).toBe('stream://localhost/t1');
      expect(url).not.toMatch(/[?&][uts]=/);
    });

    it('carries maxBitRate alone when the preference is above zero', async () => {
      localStorage.setItem('resonance.max_bitrate', '320');
      const router = createDefaultRouter(authStore, downloadStore);

      const { url } = await router.resolveSource(makeTrack({ id: 't1' }));

      expect(url).toBe('stream://localhost/t1?maxBitRate=320');
      expect(url).not.toContain('format');
      expect(url).not.toMatch(/[?&][uts]=/);
    });

    it('carries no bitrate/format param at original quality (Rust adds format=raw)', async () => {
      const router = createDefaultRouter(authStore, downloadStore);

      const { url } = await router.resolveSource(makeTrack({ id: 't1' }));

      expect(url).toBe('stream://localhost/t1');
    });

    it('percent-encodes hostile track ids', async () => {
      const router = createDefaultRouter(authStore, downloadStore);

      const { url } = await router.resolveSource(makeTrack({ id: 'a/b?c' }));

      expect(url).toBe('stream://localhost/a%2Fb%3Fc');
    });
  });
});

describe('PlayerStore', () => {
  let store: PlayerStore;
  let audio: MockAudioController;

  /**
   * The core's decision about a failure, as this test wants it — the rule is
   * the core's, and vitest cannot call Rust.
   */
  let decision: PlaybackDecision = {
    cause: 'unknown',
    action: 'skip',
    copy: 'Could not play this track',
  };

  beforeEach(() => {
    localStorage.clear();
    decision = { cause: 'unknown', action: 'skip', copy: 'Could not play this track' };
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === 'classify_playback_failure') return decision;
      if (cmd === 'scrobble_threshold') return coreScrobbleThreshold(args);
      return null;
    });
    store = new PlayerStore();
    audio = new MockAudioController();
    store.init(audio);
  });

  const tracks: QueuedTrack[] = [
    {
      id: 't1',
      url: 'url1',
      title: 'A',
      artist: 'X',
      duration: 100,
      cover_art: null,
      starred: null,
    },
    {
      id: 't2',
      url: 'url2',
      title: 'B',
      artist: 'Y',
      duration: 200,
      cover_art: null,
      starred: null,
    },
    {
      id: 't3',
      url: 'url3',
      title: 'C',
      artist: 'Z',
      duration: 300,
      cover_art: null,
      starred: null,
    },
  ];

  it('starts paused', () => {
    expect(store.isPlaying).toBe(false);
  });

  it('does not drop local media-session play/pause while isPlaying lags', () => {
    const handlers = new Map<string, (() => void) | null>();
    const originalNavigator = Object.getOwnPropertyDescriptor(globalThis, 'navigator');
    Object.defineProperty(globalThis, 'navigator', {
      configurable: true,
      value: {
        mediaSession: {
          metadata: null,
          playbackState: 'none',
          setActionHandler: (action: string, handler: (() => void) | null) => {
            handlers.set(action, handler);
          },
        },
      },
    });
    const s = new PlayerStore();
    const localAudio = new MockAudioController();
    s.init(localAudio);
    try {
      const play = vi.spyOn(localAudio, 'play');
      const pause = vi.spyOn(localAudio, 'pause');
      s.isPlaying = false;
      handlers.get('play')?.();
      handlers.get('pause')?.();
      expect(play).toHaveBeenCalledTimes(1);
      expect(pause).toHaveBeenCalledTimes(1);
    } finally {
      s.destroy();
      vi.restoreAllMocks();
      if (originalNavigator) {
        Object.defineProperty(globalThis, 'navigator', originalNavigator);
      } else {
        delete (globalThis as { navigator?: unknown }).navigator;
      }
    }
  });

  /**
   * Ticket 46 — a backend swap (768px crossing) must release the outgoing
   * controller's native listener, or every crossing accumulates one more
   * plugin-side handler feeding a discarded controller.
   */
  it('setController disposes the outgoing controller before rebinding', () => {
    const next = new MockAudioController();

    store.setController(next);

    expect(audio.disposeCalls).toBe(1);
    expect(next.disposeCalls).toBe(0);
  });

  it('sets src when playQueuedTrack is called', async () => {
    const track: QueuedTrack = {
      id: 't1',
      url: 'http://example.com/stream?id=t1',
      title: 'Song',
      artist: 'Artist',
      duration: 180,
      cover_art: null,
      starred: null,
    };
    await store.playQueuedTrack(track, [track]);
    // Re-resolved via default router (auth empty => falls back to stored URL
    // only when resolve returns empty; default router returns '' without auth).
    expect(audio.src).toBe('http://example.com/stream?id=t1');
    expect(store.currentTrack?.id).toBe('t1');
  });

  it('advances to next track on ended', async () => {
    const tracks: QueuedTrack[] = [
      {
        id: 't1',
        url: 'url1',
        title: 'A',
        artist: 'X',
        duration: 100,
        cover_art: null,
        starred: null,
      },
      {
        id: 't2',
        url: 'url2',
        title: 'B',
        artist: 'Y',
        duration: 200,
        cover_art: null,
        starred: null,
      },
    ];
    await store.playQueuedTrack(tracks[0]!, tracks);
    audio.emitEnded();
    // playNext is fire-and-forget async; flush microtasks for re-resolve.
    await Promise.resolve();
    await Promise.resolve();
    expect(store.currentTrack?.id).toBe('t2');
  });

  it('does not advance past end of queue', async () => {
    const track: QueuedTrack = {
      id: 't1',
      url: 'url1',
      title: 'A',
      artist: 'X',
      duration: 100,
      cover_art: null,
      starred: null,
    };
    await store.playQueuedTrack(track, [track]);
    audio.emitEnded();
    expect(store.currentTrack?.id).toBe('t1');
  });

  it('shows toast on stalled', () => {
    mockShowToast.mockClear();
    store.isPlaying = true;
    audio.emitStalled();
    expect(mockShowToast).toHaveBeenCalledWith(
      expect.objectContaining({ type: 'info', title: 'Buffering' }),
    );
  });

  it('retries once then skips on repeated error', async () => {
    mockShowToast.mockClear();
    const tracks: QueuedTrack[] = [
      {
        id: 't1',
        url: 'url1',
        title: 'A',
        artist: 'X',
        duration: 100,
        cover_art: null,
        starred: null,
      },
      {
        id: 't2',
        url: 'url2',
        title: 'B',
        artist: 'Y',
        duration: 200,
        cover_art: null,
        starred: null,
      },
    ];
    await store.playQueuedTrack(tracks[0]!, tracks);
    // First error: a transient media failure retries the current track once.
    decision = {
      cause: 'transient',
      action: 'retry',
      copy: 'Network hiccup — skipped for now',
    };
    audio.emitError('Media error 2');
    await Promise.resolve();
    await Promise.resolve();
    expect(store.currentTrack?.id).toBe('t1');
    expect(audio.src).toBe('url1');
    expect(mockShowToast).toHaveBeenCalledWith(
      expect.objectContaining({
        title: 'Playback failed',
        message: expect.stringContaining('Retrying'),
      }),
    );
    // Second error: fixed per-cause copy (never the raw text) + visible skip.
    decision = {
      cause: 'transient',
      action: 'skip',
      copy: 'Network hiccup — skipped for now',
    };
    audio.emitError('Media error 2');
    // The decision comes from the core and the queue advances over a round
    // trip, so the skip settles a tick or two later.
    await vi.waitFor(() => expect(store.currentTrack?.id).toBe('t2'));
    expect(store.skippedTrackIds).toContain('t1');
    expect(mockShowToast).toHaveBeenCalledWith(
      expect.objectContaining({
        type: 'error',
        message: expect.stringContaining('Network hiccup — skipped for now — skipping A'),
      }),
    );
  });

  describe('playTrack', () => {
    it('resolves source through injected PlaybackRouter', async () => {
      const router = new FakePlaybackRouter();
      const s = new PlayerStore({
        queue: new QueueClient(new FakeQueueApi()),
        playbackRouter: router,
      });
      const a = new MockAudioController();
      s.init(a);

      const track = makeTrack({ id: 't1' });
      await s.playTrack(track, []);

      expect(router.resolveSourceCalls).toHaveLength(1);
      expect(router.resolveSourceCalls[0]?.id).toBe('t1');
    });

    it('passes resolved URL to audio.setSrc', async () => {
      const router = new FakePlaybackRouter();
      router.resolvedUrl = 'http://remote/stream?id=t1';
      const s = new PlayerStore({
        queue: new QueueClient(new FakeQueueApi()),
        playbackRouter: router,
      });
      const a = new MockAudioController();
      s.init(a);

      await s.playTrack(makeTrack({ id: 't1' }), []);

      expect(a.src).toBe('http://remote/stream?id=t1');
    });

    it('handles local file source', async () => {
      const router = new FakePlaybackRouter();
      router.resolvedUrl = 'file:///downloads/t1.mp3';
      router.resolvedIsLocal = true;
      const s = new PlayerStore({
        queue: new QueueClient(new FakeQueueApi()),
        playbackRouter: router,
      });
      const a = new MockAudioController();
      s.init(a);

      await s.playTrack(makeTrack({ id: 't1' }), []);

      expect(a.src).toBe('file:///downloads/t1.mp3');
      expect(s.currentTrack?.id).toBe('t1');
    });

    it('sets currentTrack from resolved track', async () => {
      const router = new FakePlaybackRouter();
      const s = new PlayerStore({
        queue: new QueueClient(new FakeQueueApi()),
        playbackRouter: router,
      });
      const a = new MockAudioController();
      s.init(a);

      await s.playTrack(makeTrack({ id: 't42', title: 'My Song' }), []);

      expect(s.currentTrack?.id).toBe('t42');
      expect(s.currentTrack?.title).toBe('My Song');
    });

    it('does nothing when audio is not initialized', async () => {
      const router = new FakePlaybackRouter();
      const s = new PlayerStore({
        queue: new QueueClient(new FakeQueueApi()),
        playbackRouter: router,
      });

      await s.playTrack(makeTrack(), []);

      expect(router.resolveSourceCalls).toHaveLength(0);
    });
  });

  describe('the injected queue client', () => {
    it('uses the injected queue client', async () => {
      const qm = new QueueClient(new FakeQueueApi());
      const s = new PlayerStore({ queue: qm });
      const a = new MockAudioController();
      s.init(a);

      const track: QueuedTrack = {
        id: 't1',
        url: 'url1',
        title: 'A',
        artist: 'X',
        duration: 100,
        cover_art: null,
        starred: null,
      };
      await s.playQueuedTrack(track, [track]);

      expect(qm.queue).toHaveLength(1);
      expect(qm.currentTrack?.id).toBe('t1');
    });
  });

  describe('volume persistence', () => {
    it('defaults to 1.0 when no saved volume', () => {
      expect(store.volume).toBe(1);
      expect(audio.lastVolume).toBe(1);
    });

    it('restores saved volume on init', () => {
      localStorage.setItem('resonance.volume', '0.5');
      const s = new PlayerStore();
      const a = new MockAudioController();
      s.init(a);

      expect(s.volume).toBe(0.5);
      expect(a.lastVolume).toBe(0.5);
    });

    it('clamps saved volume > 1 to 1', () => {
      localStorage.setItem('resonance.volume', '1.5');
      const s = new PlayerStore();
      const a = new MockAudioController();
      s.init(a);

      expect(s.volume).toBe(1);
      expect(a.lastVolume).toBe(1);
    });

    it('clamps saved volume < 0 to 0', () => {
      localStorage.setItem('resonance.volume', '-0.3');
      const s = new PlayerStore();
      const a = new MockAudioController();
      s.init(a);

      expect(s.volume).toBe(0);
      expect(a.lastVolume).toBe(0);
    });

    it('defaults to 1.0 for NaN saved volume', () => {
      localStorage.setItem('resonance.volume', 'banana');
      const s = new PlayerStore();
      const a = new MockAudioController();
      s.init(a);

      expect(s.volume).toBe(1);
      expect(a.lastVolume).toBe(1);
    });

    it('persists volume on setVolume', () => {
      store.setVolume(0.3);
      expect(store.volume).toBe(0.3);
      expect(audio.lastVolume).toBe(0.3);
      expect(localStorage.getItem('resonance.volume')).toBe('0.3');
    });

    it('clamps volume on setVolume', () => {
      store.setVolume(1.5);
      expect(store.volume).toBe(1);
      expect(localStorage.getItem('resonance.volume')).toBe('1');

      store.setVolume(-0.5);
      expect(store.volume).toBe(0);
      expect(localStorage.getItem('resonance.volume')).toBe('0');
    });
  });

  describe('buffered ranges', () => {
    it('starts with empty buffered array', () => {
      expect(store.buffered).toEqual([]);
    });

    it('updates buffered on progress event', () => {
      const ranges = [
        { start: 0, end: 30 },
        { start: 60, end: 90 },
      ];
      audio.emitProgress(ranges);
      expect(store.buffered).toEqual(ranges);
    });

    it('handles empty buffered ranges', () => {
      audio.emitProgress([]);
      expect(store.buffered).toEqual([]);
    });

    it('replaces previous buffered ranges on new progress event', () => {
      audio.emitProgress([{ start: 0, end: 30 }]);
      expect(store.buffered).toEqual([{ start: 0, end: 30 }]);

      audio.emitProgress([{ start: 0, end: 60 }]);
      expect(store.buffered).toEqual([{ start: 0, end: 60 }]);
    });
  });

  describe('playback speed', () => {
    it('defaults to 1.0x', () => {
      expect(store.playbackRate).toBe(1);
      expect(audio.lastPlaybackRate).toBe(1);
    });

    it('restores saved speed on init', () => {
      localStorage.setItem('resonance.playback_speed', '1.5');
      const s = new PlayerStore();
      const a = new MockAudioController();
      s.init(a);

      expect(s.playbackRate).toBe(1.5);
      expect(a.lastPlaybackRate).toBe(1.5);
    });

    it('persists speed on setPlaybackRate', () => {
      store.setPlaybackRate(2);
      expect(store.playbackRate).toBe(2);
      expect(audio.lastPlaybackRate).toBe(2);
      expect(localStorage.getItem('resonance.playback_speed')).toBe('2');
    });

    it('clamps invalid speed to 1', () => {
      store.setPlaybackRate(1.3);
      expect(store.playbackRate).toBe(1);
      expect(audio.lastPlaybackRate).toBe(1);
    });

    it('cycles through valid speeds', () => {
      store.setPlaybackRate(0.5);
      expect(store.playbackRate).toBe(0.5);

      store.setPlaybackRate(1.5);
      expect(store.playbackRate).toBe(1.5);

      store.setPlaybackRate(2);
      expect(store.playbackRate).toBe(2);
    });
  });

  describe('addToQueue', () => {
    it('appends a resolved track to the queue', async () => {
      const router = new FakePlaybackRouter();
      const s = new PlayerStore({
        queue: new QueueClient(new FakeQueueApi()),
        playbackRouter: router,
      });
      const a = new MockAudioController();
      s.init(a);

      await s.addToQueue(makeTrack({ id: 't1' }));
      expect(s.queue).toHaveLength(1);
      expect(s.queue[0]?.id).toBe('t1');
    });

    it('does not change currentTrack when queue is empty', async () => {
      const router = new FakePlaybackRouter();
      const s = new PlayerStore({
        queue: new QueueClient(new FakeQueueApi()),
        playbackRouter: router,
      });
      const a = new MockAudioController();
      s.init(a);

      await s.addToQueue(makeTrack({ id: 't1' }));
      expect(s.currentTrack).toBeNull();
    });

    it('appends after existing queue without replacing', async () => {
      const router = new FakePlaybackRouter();
      const s = new PlayerStore({
        queue: new QueueClient(new FakeQueueApi()),
        playbackRouter: router,
      });
      const a = new MockAudioController();
      s.init(a);

      await s.playQueuedTrack(
        {
          id: 't1',
          url: 'url1',
          title: 'A',
          artist: 'X',
          duration: 100,
          cover_art: null,
          starred: null,
        },
        [
          {
            id: 't1',
            url: 'url1',
            title: 'A',
            artist: 'X',
            duration: 100,
            cover_art: null,
            starred: null,
          },
        ],
      );
      await s.addToQueue(makeTrack({ id: 't2' }));

      expect(s.queue).toHaveLength(2);
      expect(s.queue[0]?.id).toBe('t1');
      expect(s.queue[1]?.id).toBe('t2');
      expect(s.currentTrack?.id).toBe('t1');
    });

    it('does nothing when audio is not initialized', async () => {
      const router = new FakePlaybackRouter();
      const s = new PlayerStore({
        queue: new QueueClient(new FakeQueueApi()),
        playbackRouter: router,
      });

      await s.addToQueue(makeTrack({ id: 't1' }));
      expect(s.queue).toHaveLength(0);
    });
  });

  describe('clearQueue', () => {
    it('empties the queue', async () => {
      await store.playQueuedTrack(
        {
          id: 't1',
          url: 'url1',
          title: 'A',
          artist: 'X',
          duration: 100,
          cover_art: null,
          starred: null,
        },
        [
          {
            id: 't1',
            url: 'url1',
            title: 'A',
            artist: 'X',
            duration: 100,
            cover_art: null,
            starred: null,
          },
          {
            id: 't2',
            url: 'url2',
            title: 'B',
            artist: 'Y',
            duration: 200,
            cover_art: null,
            starred: null,
          },
        ],
      );
      await store.clearQueue();
      expect(store.queue).toHaveLength(0);
    });

    it('stops playback', async () => {
      await await store.playQueuedTrack(
        {
          id: 't1',
          url: 'url1',
          title: 'A',
          artist: 'X',
          duration: 100,
          cover_art: null,
          starred: null,
        },
        [
          {
            id: 't1',
            url: 'url1',
            title: 'A',
            artist: 'X',
            duration: 100,
            cover_art: null,
            starred: null,
          },
        ],
      );
      await store.clearQueue();
      expect(store.isPlaying).toBe(false);
    });

    it('clears currentTrack', async () => {
      await store.playQueuedTrack(
        {
          id: 't1',
          url: 'url1',
          title: 'A',
          artist: 'X',
          duration: 100,
          cover_art: null,
          starred: null,
        },
        [
          {
            id: 't1',
            url: 'url1',
            title: 'A',
            artist: 'X',
            duration: 100,
            cover_art: null,
            starred: null,
          },
        ],
      );
      await store.clearQueue();
      expect(store.currentTrack).toBeNull();
    });
  });

  describe('playTrackInQueue', () => {
    it('jumps to the track at the given index and plays it', async () => {
      await store.playQueuedTrack(tracks[0]!, tracks);
      await store.playTrackInQueue(2);

      expect(store.currentTrack?.id).toBe('t3');
      expect(audio.src).toBe('url3');
    });

    it('does nothing for out-of-bounds index', async () => {
      const track: QueuedTrack = {
        id: 't1',
        url: 'url1',
        title: 'A',
        artist: 'X',
        duration: 100,
        cover_art: null,
        starred: null,
      };
      await store.playQueuedTrack(track, [track]);
      await store.playTrackInQueue(5);

      expect(store.currentTrack?.id).toBe('t1');
    });
  });

  describe('queue advance does not collapse queue (regression)', () => {
    it('playNext keeps full queue', async () => {
      await store.playQueuedTrack(tracks[0]!, tracks);
      await store.playNext();
      await Promise.resolve();
      await Promise.resolve();
      expect(store.currentTrack?.id).toBe('t2');
      expect(store.queue).toHaveLength(3);
    });

    it('repeated playNext walks queue without shrinking it', async () => {
      await store.playQueuedTrack(tracks[0]!, tracks);
      await store.playNext();
      await Promise.resolve();
      await Promise.resolve();
      await store.playNext();
      await Promise.resolve();
      await Promise.resolve();
      expect(store.currentTrack?.id).toBe('t3');
      expect(store.queue).toHaveLength(3);
    });
  });

  describe('removeFromQueue', () => {
    it('removing current track plays the next track', async () => {
      await store.playQueuedTrack(tracks[0]!, tracks);
      await store.removeFromQueue(0);
      // The player asks the core for the next track's ReplayGain before it
      // opens it, so the load settles a round trip later than it used to.
      await vi.waitFor(() => expect(audio.src).toBe('url2'));
      expect(store.currentTrack?.id).toBe('t2');
      expect(store.queue).toHaveLength(2);
    });

    it('removing last remaining track stops playback', async () => {
      await store.playQueuedTrack(tracks[0]!, [tracks[0]!]);
      await store.removeFromQueue(0);
      expect(store.currentTrack).toBeNull();
      expect(store.isPlaying).toBe(false);
      expect(store.queue).toHaveLength(0);
    });

    it('removing a non-current track keeps playing current', async () => {
      await store.playQueuedTrack(tracks[0]!, tracks);
      const srcBefore = audio.src;
      await store.removeFromQueue(2);
      expect(store.currentTrack?.id).toBe('t1');
      expect(audio.src).toBe(srcBefore);
      expect(store.queue).toHaveLength(2);
    });
  });

  describe('restoreQueue', () => {
    beforeEach(() => {
      vi.mocked(invoke).mockReset();
    fakeQueueApi.reset();
    });

    it('no-ops when no saved queue exists', async () => {
      vi.mocked(invoke).mockResolvedValue(null);
      const s = new PlayerStore();

      await s.restoreQueue();
      expect(s.queue).toHaveLength(0);
      expect(s.currentTrack).toBeNull();
    });

    it('no-ops when saved queue is empty', async () => {
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === 'load_queue_state')
          return { tracks: [], index: 0, shuffle: false, repeat_mode: 'off' };
        if (cmd === 'load_queue_track_json') return '[]';
        return null;
      });
      const s = new PlayerStore();

      await s.restoreQueue();
      expect(s.queue).toHaveLength(0);
    });

    it('restores valid queue with correct index', async () => {
      const savedState: QueueState = {
        tracks: [
          { id: 't1', title: 'A', artist: 'X', duration: 100, cover_art: null, starred: null },
          { id: 't2', title: 'B', artist: 'Y', duration: 200, cover_art: null, starred: null },
        ],
        index: 1,
        shuffle: true,
        repeat_mode: 'all',
      };
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === 'load_queue_state') return savedState;
        if (cmd === 'load_queue_track_json') return JSON.stringify(savedState.tracks);
        if (cmd === 'prune_stale_queue_state') return JSON.stringify(savedState.tracks);
        if (cmd === 'queue_adopt')
          return {
            source: 'local',
            tracks: savedState.tracks,
            index: savedState.index,
            shuffle: savedState.shuffle,
            repeat: savedState.repeat_mode,
            resume_seconds: null,
            resume_track_id: null,
          };
        return null;
      });
      const s = new PlayerStore({
        playbackRouter: {
          resolveSource: async (track) => ({ url: `http://s/${track.id}`, isLocal: false }),
          toQueuedTrack: (track) => ({
            id: track.id,
            url: `http://s/${track.id}`,
            title: track.title,
            artist: track.artist ?? '',
            duration: track.duration,
            cover_art: track.cover_art,
            starred: track.starred,
          }),
        },
      });

      await s.restoreQueue();
      expect(s.queue).toHaveLength(2);
      // The queue itself holds no URL — the core's queue never does — so the
      // tracks are identified by their ids, and the URL the player resolved
      // for them lives beside the queue.
      expect(s.queue.map((t) => t.id)).toEqual(['t1', 't2']);
      expect(s.currentTrack?.id).toBe('t2');
      expect(s.shuffle).toBe(true);
      expect(s.repeat).toBe('all');
    });

    it('prefers the server play queue and its position over the local copy', async () => {
      const localState: QueueState = {
        tracks: [
          { id: 'l1', title: 'Local', artist: 'X', duration: 100, cover_art: null, starred: null },
        ],
        index: 0,
        shuffle: true,
        repeat_mode: 'all',
      };
      const serverQueue = {
        tracks: [
          { id: 's1', title: 'One', artist: 'X', duration: 300, cover_art: null, starred: null },
          { id: 's2', title: 'Two', artist: 'Y', duration: 240, cover_art: null, starred: null },
        ],
        index: 1,
        position_ms: 42_000,
      };
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === 'load_queue_state') return localState;
        if (cmd === 'get_server_play_queue') return serverQueue;
        if (cmd === 'queue_adopt')
          return {
            source: 'server',
            tracks: serverQueue.tracks,
            index: 1,
            shuffle: true,
            repeat: 'all',
            resume_seconds: 42,
            resume_track_id: 's2',
          };
        return null;
      });
      const s = new PlayerStore({
        playbackRouter: {
          resolveSource: async (track) => ({ url: `http://s/${track.id}`, isLocal: false }),
          toQueuedTrack: (track) => ({
            id: track.id,
            url: `http://s/${track.id}`,
            title: track.title,
            artist: track.artist ?? '',
            duration: track.duration,
            cover_art: track.cover_art,
            starred: track.starred,
          }),
        },
      });

      await s.restoreQueue();
      // The other client's session wins, and this device's shuffle/repeat
      // preferences survive because Subsonic stores neither.
      expect(s.queue.map((t) => t.id)).toEqual(['s1', 's2']);
      expect(s.currentTrack?.id).toBe('s2');
      expect(s.currentTime).toBe(42);
      expect(s.shuffle).toBe(true);
      expect(s.repeat).toBe('all');
    });


    it('prunes stale tracks and re-saves', async () => {
      const savedState: QueueState = {
        tracks: [
          { id: 't1', title: 'A', artist: 'X', duration: 100, cover_art: null, starred: null },
          { id: 't2', title: 'B', artist: 'Y', duration: 200, cover_art: null, starred: null },
        ],
        index: 0,
        shuffle: false,
        repeat_mode: 'off',
      };
      const prunedTracks = [
        { id: 't1', title: 'A', artist: 'X', duration: 100, cover_art: null, starred: null },
      ];
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === 'load_queue_state') return savedState;
        if (cmd === 'load_queue_track_json') return JSON.stringify(savedState.tracks);
        if (cmd === 'prune_stale_queue_state') return JSON.stringify(prunedTracks);
        if (cmd === 'save_queue_state') return undefined;
        if (cmd === 'queue_adopt')
          return {
            source: 'local',
            tracks: prunedTracks,
            index: 0,
            shuffle: false,
            repeat: 'off',
            resume_seconds: null,
            resume_track_id: null,
          };
        return null;
      });
      const s = new PlayerStore({
        playbackRouter: {
          resolveSource: async (track) => ({ url: `http://s/${track.id}`, isLocal: false }),
          toQueuedTrack: (track) => ({
            id: track.id,
            url: `http://s/${track.id}`,
            title: track.title,
            artist: track.artist ?? '',
            duration: track.duration,
            cover_art: track.cover_art,
            starred: track.starred,
          }),
        },
      });

      await s.restoreQueue();
      expect(vi.mocked(invoke)).toHaveBeenCalledWith('save_queue_state', expect.anything());
      expect(s.queue).toHaveLength(1);
      expect(s.queue[0]?.id).toBe('t1');
    });

    it('handles all tracks becoming stale', async () => {
      const savedState: QueueState = {
        tracks: [
          { id: 't99', title: 'X', artist: 'Y', duration: 100, cover_art: null, starred: null },
        ],
        index: 0,
        shuffle: false,
        repeat_mode: 'off',
      };
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === 'load_queue_state') return savedState;
        if (cmd === 'load_queue_track_json') return JSON.stringify(savedState.tracks);
        if (cmd === 'prune_stale_queue_state') return '[]';
        return null;
      });
      const s = new PlayerStore();

      await s.restoreQueue();
      expect(s.queue).toHaveLength(0);
      expect(s.currentTrack).toBeNull();
    });

    it('handles dependency failure gracefully', async () => {
      const consoleSpy = vi.spyOn(console, 'error').mockImplementation(() => {});
      vi.mocked(invoke).mockRejectedValue(new Error('IPC failed'));
      const s = new PlayerStore();

      await s.restoreQueue();
      expect(s.queue).toHaveLength(0);
      expect(consoleSpy).toHaveBeenCalled();
      consoleSpy.mockRestore();
    });

    it('tolerates malformed server queue or missing tracks array without throwing', async () => {
      const consoleSpy = vi.spyOn(console, 'error').mockImplementation(() => {});
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === 'get_server_play_queue') return [];
        if (cmd === 'load_queue_state') {
          return { queue_index: 0, shuffle: false, repeat_mode: 'off' };
        }
        return null;
      });
      const s = new PlayerStore();

      await s.restoreQueue();
      expect(s.queue).toHaveLength(0);
      expect(consoleSpy).not.toHaveBeenCalled();
      consoleSpy.mockRestore();
    });
  });

  describe('capability flags', () => {
    it('mirrors an unsupported-volume controller after init', () => {
      const s = new PlayerStore();
      s.init(new MockAudioController({ supportsVolume: false, supportsPlaybackRate: false }));
      expect(s.supportsVolume).toBe(false);
      expect(s.supportsPlaybackRate).toBe(false);
    });

    it('mirrors a fully-capable controller after init', () => {
      // `store` from the outer beforeEach was inited with the default mock.
      expect(store.supportsVolume).toBe(true);
      expect(store.supportsPlaybackRate).toBe(true);
    });

    it('setVolume updates state but never calls a controller that cannot apply it', () => {
      const c = new MockAudioController({ supportsVolume: false });
      const s = new PlayerStore();
      s.init(c);

      s.setVolume(0.5);

      expect(s.volume).toBe(0.5);
      expect(c.volumeCalls).toHaveLength(0);
      expect(localStorage.getItem('resonance.volume')).toBe('0.5');
    });

    it('setPlaybackRate persists the preference without calling the controller', () => {
      const c = new MockAudioController({ supportsPlaybackRate: false });
      const s = new PlayerStore();
      s.init(c);

      s.setPlaybackRate(1.5);

      expect(s.playbackRate).toBe(1.5);
      expect(c.playbackRateCalls).toHaveLength(0);
      expect(localStorage.getItem('resonance.playback_speed')).toBe('1.5');
    });

    it('seek goes straight to the controller with no volume ramp', () => {
      const c = new MockAudioController({ supportsVolume: false });
      const s = new PlayerStore();
      s.init(c);

      s.seek(30);

      expect(c.seekCalls).toEqual([30]);
      expect(c.volumeCalls).toHaveLength(0);
    });
  });

  describe('crossfade failure handling', () => {
    /** Minimal stand-in for the second HTMLAudioElement used by crossfade. */
    class FakeCrossAudio {
      static instances: FakeCrossAudio[] = [];
      static failNextPlay = false;
      static syncThrowOnPlay = false;
      src = '';
      currentSrc = '';
      volume = 1;
      preload = '';
      currentTime = 0;
      paused = true;

      constructor() {
        FakeCrossAudio.instances.push(this);
      }

      play(): Promise<void> {
        if (FakeCrossAudio.syncThrowOnPlay) throw new Error('sync boom');
        this.paused = false;
        if (FakeCrossAudio.failNextPlay) {
          FakeCrossAudio.failNextPlay = false;
          return Promise.reject(new Error('play failed'));
        }
        return Promise.resolve();
      }

      pause() {
        this.paused = true;
      }

      removeAttribute(name: string) {
        if (name === 'src') this.src = '';
      }
    }

    let rafCallbacks: Map<number, (t: number) => void>;
    let rafId: number;
    let storeX: PlayerStore;
    let ctrl: MockAudioController;
    // Saved so afterEach restores only these — vi.unstubAllGlobals() would also
    // wipe the file-level localStorage stub.
    const originalAudio = globalThis.Audio;
    const originalRaf = globalThis.requestAnimationFrame;
    const originalCaf = globalThis.cancelAnimationFrame;

    const flushMicrotasks = () => new Promise((r) => setTimeout(r, 0));
    const flushRaf = (now = performance.now() + 1_000_000) => {
      const cbs = [...rafCallbacks.values()];
      rafCallbacks.clear();
      cbs.forEach((cb) => cb(now));
    };
    const crossfadeToasts = () =>
      vi
        .mocked(mockShowToast)
        .mock.calls.filter((c) => (c[0] as { title?: string })?.title === 'Crossfade failed');

    beforeEach(() => {
      mockShowToast.mockClear();
      FakeCrossAudio.instances = [];
      FakeCrossAudio.failNextPlay = false;
      FakeCrossAudio.syncThrowOnPlay = false;
      rafCallbacks = new Map();
      rafId = 0;
      // Assigned directly (not vi.stubGlobal) so afterEach can restore exactly
      // these three without touching the file-level localStorage stub.
      globalThis.Audio = FakeCrossAudio as unknown as typeof Audio;
      globalThis.requestAnimationFrame = ((cb: (t: number) => void) => {
        rafId += 1;
        rafCallbacks.set(rafId, cb);
        return rafId;
      }) as typeof requestAnimationFrame;
      globalThis.cancelAnimationFrame = ((id: number) => {
        rafCallbacks.delete(id);
      }) as typeof cancelAnimationFrame;
      localStorage.setItem('resonance.crossfade_seconds', '5');
      storeX = new PlayerStore();
      ctrl = new MockAudioController();
      storeX.init(ctrl);
    });

    afterEach(() => {
      // Restore only what this block stubbed — vi.unstubAllGlobals() would also
      // wipe the file-level localStorage stub.
      globalThis.Audio = originalAudio;
      globalThis.requestAnimationFrame = originalRaf;
      globalThis.cancelAnimationFrame = originalCaf;
    });

    /** Queue t1+t2, report playing with 100s duration, move to 98s (2s left). */
    const armNearTrackEnd = async () => {
      await storeX.playQueuedTrack(tracks[0]!, tracks);
      ctrl.emitPlay();
      ctrl.emitLoadedMetadata(100);
      ctrl.emitTimeUpdate(98);
      await flushMicrotasks();
    };

    it('keeps the outgoing track and warns when the incoming element fails to start', async () => {
      FakeCrossAudio.failNextPlay = true;

      await armNearTrackEnd();

      expect(crossfadeToasts()).toHaveLength(1);
      expect(crossfadeToasts()[0]![0]).toEqual(
        expect.objectContaining({
          type: 'warning',
          message: expect.stringContaining('Kept playing A'),
        }),
      );
      expect(storeX.currentTrack?.id).toBe('t1');
      expect(storeX.isPlaying).toBe(true);
      // Outgoing volume restored after the aborted ramp.
      expect(ctrl.lastVolume).toBe(1);
    });

    it('blocks retry spam after a failed crossfade (one warning per track)', async () => {
      FakeCrossAudio.failNextPlay = true;

      await armNearTrackEnd();
      expect(crossfadeToasts()).toHaveLength(1);

      // Further timeupdates near the end must not attempt another fade.
      ctrl.emitTimeUpdate(97);
      ctrl.emitTimeUpdate(96);
      await flushMicrotasks();

      expect(crossfadeToasts()).toHaveLength(1);
      expect(FakeCrossAudio.instances).toHaveLength(1);
    });

    it('surfaces a synchronous failure during crossfade setup instead of dying silently', async () => {
      FakeCrossAudio.syncThrowOnPlay = true;

      await armNearTrackEnd();

      expect(crossfadeToasts()).toHaveLength(1);
      expect(crossfadeToasts()[0]![0]).toEqual(
        expect.objectContaining({
          type: 'warning',
          message: expect.stringContaining('Kept playing A'),
        }),
      );
      expect(storeX.currentTrack?.id).toBe('t1');
    });

    it('toasts and retries when the handoff play fails at the end of the ramp', async () => {
      await armNearTrackEnd();
      expect(FakeCrossAudio.instances).toHaveLength(1);

      // Complete the volume ramp → finishCrossfade hands off to the
      // controller. The hand-off is scheduled after the queue answers, so the
      // microtasks are flushed before the frame that runs it — the browser
      // does the same, and the test has to model it.
      flushRaf();
      await flushMicrotasks();
      expect(storeX.currentTrack?.id).toBe('t2');

      ctrl.failNextPlayOnce();
      flushRaf(); // runs the deferred seek+play guard
      await flushMicrotasks();

      expect(mockShowToast).toHaveBeenCalledWith(
        expect.objectContaining({
          type: 'error',
          message: expect.stringContaining('Could not continue B — retrying'),
        }),
      );
      // The retry path re-resolved and restarted playback.
      expect(ctrl.src).toBe('url2');
      expect(storeX.currentTrack?.id).toBe('t2');
    });

    it('advances the queue on a successful crossfade handoff', async () => {
      await armNearTrackEnd();

      flushRaf(); // ramp completes → finishCrossfade
      await flushMicrotasks(); // the queue answers; the hand-off is scheduled
      flushRaf(); // deferred seek + play (succeeds)
      await flushMicrotasks();

      expect(storeX.currentTrack?.id).toBe('t2');
      expect(ctrl.src).toBe('url2');
      expect(crossfadeToasts()).toHaveLength(0);
    });

    it('skips crossfade with a one-line log when the controller cannot fade volume', async () => {
      const infoSpy = vi.spyOn(console, 'info').mockImplementation(() => {});
      const c = new MockAudioController({ supportsVolume: false });
      const s = new PlayerStore();
      s.init(c);
      await s.playQueuedTrack(tracks[0]!, tracks);
      c.emitPlay();
      c.emitLoadedMetadata(100);

      c.emitTimeUpdate(98);
      c.emitTimeUpdate(97);
      await flushMicrotasks();

      const skipMsg = 'Crossfade skipped: audio controller does not support volume fades';
      expect(infoSpy.mock.calls.filter((a) => a[0] === skipMsg)).toHaveLength(1);
      // The prefetcher (ticket 18) warms the shared shadow element for the
      // hard cut — it must sit unused: no ramp, no play, no toast.
      expect(FakeCrossAudio.instances).toHaveLength(1);
      expect(FakeCrossAudio.instances[0]!.paused).toBe(true);
      expect(crossfadeToasts()).toHaveLength(0);
      infoSpy.mockRestore();
    });

    it('honors reduced motion: no ramp is scheduled, the boundary is a cut', async () => {
      // This file runs in the node environment — prefersReducedMotion() only
      // consults `window.matchMedia`, so provide a window that says "reduce".
      const holder = globalThis as unknown as { window?: unknown };
      const originalWindow = holder.window;
      holder.window = {
        matchMedia: (query: string) => ({
          matches: query.includes('prefers-reduced-motion'),
          media: query,
          onchange: null,
          addEventListener: () => {},
          removeEventListener: () => {},
          addListener: () => {},
          removeListener: () => {},
          dispatchEvent: () => false,
        }),
      };
      try {
        await armNearTrackEnd();

        // The prefetcher may have warmed the shadow element, but the crossfade
        // never started: no animation frame was scheduled, no toast, no handoff.
        expect(rafCallbacks.size).toBe(0);
        expect(crossfadeToasts()).toHaveLength(0);
        expect(storeX.currentTrack?.id).toBe('t1');

        flushRaf(); // would hand off only if a ramp had been armed
        await flushMicrotasks();
        expect(storeX.currentTrack?.id).toBe('t1');
        expect(ctrl.src).toBe('url1'); // outgoing audio untouched
      } finally {
        holder.window = originalWindow;
      }
    });
  });
});

/**
 * Ticket 01 — the native audio plugin cannot resolve `stream://`, so the one
 * `setSrc` funnel asks Rust to mint a direct URL (`mint_stream_url`). That
 * mint is the only place a live credential leaves Rust; the desktop webview
 * resolves `stream://` itself and must never invoke it.
 */
describe('native audio controller (stream:// minting)', () => {
  /** A router that always resolves to the given URL, whatever auth says. */
  const routerFor = (url: string) => ({
    resolveSource: async () => ({ url, isLocal: false }),
    toQueuedTrack: (t: TrackRow): QueuedTrack => ({
      id: t.id,
      url,
      title: t.title,
      artist: t.artist ?? '',
      duration: t.duration,
      cover_art: t.cover_art,
      starred: t.starred,
    }),
  });

  const MINTED =
    'https://music.example.com/rest/stream?u=user&t=tok123&s=salt456' +
    '&v=1.16.1&c=resonance&f=json&id=t1&format=raw';

  beforeEach(() => {
    vi.mocked(invoke).mockReset();
    fakeQueueApi.reset();
    vi.mocked(invoke).mockResolvedValue(null);
    vi.mocked(nativeAudio.setSource).mockClear();
    vi.mocked(nativeAudio.play).mockClear();
    mockShowToast.mockClear();
  });

  /** Dynamic imports resolve after the awaited call — drain a macrotask. */
  const settled = () => new Promise((r) => setTimeout(r, 0));

  it('mints a direct URL for the native player instead of loading stream://', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) =>
      cmd === 'mint_stream_url' ? MINTED : null,
    );
    const store = new PlayerStore({ playbackRouter: routerFor('stream://localhost/t1') });
    store.init(new NativeAudioController());

    await store.playTrack(makeTrack({ id: 't1' }));
    await settled();

    expect(vi.mocked(invoke)).toHaveBeenCalledWith('mint_stream_url', {
      streamUrl: 'stream://localhost/t1',
    });
    // setSource/play reach the plugin through a dynamic import — poll rather
    // than guess how many turns loading that module needs.
    await vi.waitFor(() =>
      expect(nativeAudio.setSource).toHaveBeenCalledWith(
        expect.objectContaining({ src: MINTED }),
      ),
    );
    await vi.waitFor(() => expect(nativeAudio.play).toHaveBeenCalled());
  });

  it('loads no source and plays nothing when the mint fails, and says why', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'mint_stream_url') throw new Error('unauthenticated');
      return null;
    });
    const store = new PlayerStore({ playbackRouter: routerFor('stream://localhost/t1') });
    store.init(new NativeAudioController());

    await store.playTrack(makeTrack({ id: 't1' }));
    await settled();

    // No stale source left behind for play() to run against.
    expect(nativeAudio.setSource).not.toHaveBeenCalled();
    await settled();
    expect(nativeAudio.play).not.toHaveBeenCalled();
    expect(mockShowToast).toHaveBeenCalledWith(
      expect.objectContaining({
        type: 'error',
        message: expect.stringContaining('Could not prepare an authenticated stream'),
      }),
    );
    expect(store.isPlaying).toBe(false);
  });

  it('never mints for the desktop HTML controller — stream:// is passed through', async () => {
    const audio = new MockAudioController();
    const store = new PlayerStore({ playbackRouter: routerFor('stream://localhost/t1') });
    store.init(audio);

    await store.playTrack(makeTrack({ id: 't1' }));
    await settled();

    expect(audio.src).toBe('stream://localhost/t1');
    expect(vi.mocked(invoke)).not.toHaveBeenCalledWith('mint_stream_url', expect.anything());
  });
});

describe('MPRIS bridge (desktop media keys)', () => {
  const track: QueuedTrack = {
    id: 't1',
    url: 'http://example.com/stream?id=t1',
    title: 'Slow Tide',
    artist: 'The Tides',
    duration: 180,
    cover_art: null,
    starred: null,
  };

  let store: PlayerStore;
  let audio: MockAudioController;
  let command: ((c: MediaCommand) => void) | undefined;
  let cleanup: ReturnType<typeof vi.fn>;

  const lastReport = () =>
    vi.mocked(mockReportPlayback).mock.calls.at(-1)?.[0] as Record<string, unknown> | undefined;
  /** The media commands answer over a round trip, so the test waits for them. */
  const flush = () => new Promise<void>((r) => setTimeout(r, 0));

  beforeEach(() => {
    localStorage.clear();
    mockReportPlayback.mockClear();
    mockOnMediaCommand.mockClear();
    cleanup = vi.fn();
    mockOnMediaCommand.mockReturnValue(cleanup);
    fakeQueueApi.reset();
    store = new PlayerStore();
    audio = new MockAudioController();
    store.init(audio);
    command = mockOnMediaCommand.mock.calls[0]?.[0] as
      | ((c: MediaCommand) => void)
      | undefined;
  });

  it('subscribes to media commands exactly once, and only on init', () => {
    expect(mockOnMediaCommand).toHaveBeenCalledTimes(1);
    expect(typeof command).toBe('function');
  });

  it('opens with a stopped snapshot and no position tick outside Tauri', () => {
    expect(lastReport()).toMatchObject({ status: 'stopped', title: undefined, seeked: false });
    // The 1s Position tick is desktop-only; a plain browser must not pay for it.
    expect((store as unknown as { _mprisTimer: unknown })._mprisTimer).toBeNull();
  });

  it('reports the track as it loads, then playing once the controller starts', async () => {
    await store.playQueuedTrack(track, [track]);

    expect(lastReport()).toMatchObject({
      status: 'paused',
      title: 'Slow Tide',
      artist: 'The Tides',
      durationMs: 180_000,
      positionMs: 0,
      volume: 1,
      shuffle: false,
      repeat: 'off',
      trackId: 't1',
      // One track, repeat off: the queue's next() has nowhere to go.
      hasNext: false,
      hasPrevious: true,
      seeked: false,
    });

    audio.emitPlay();
    expect(lastReport()).toMatchObject({ status: 'playing' });
  });

  it('flags the next snapshot after a seek (MPRIS Seeked)', async () => {
    await store.playQueuedTrack(track, [track]);
    audio.emitPlay();

    store.seek(30);

    // The equal-power fade lands the real seek ~100ms later; wait for it.
    await vi.waitFor(() => expect(lastReport()?.['seeked']).toBe(true));
    expect(audio.seekCalls).toContain(30);
    // …and the flag is spent, so ordinary reports do not re-announce a seek.
    store.setVolume(0.5);
    expect(lastReport()?.['seeked']).toBe(false);
  });

  it('reports volume, shuffle and repeat changes immediately', async () => {
    store.setVolume(0.42);
    expect(lastReport()).toMatchObject({ volume: 0.42 });

    await store.toggleShuffle();
    expect(lastReport()).toMatchObject({ shuffle: true });

    await store.toggleRepeat();
    expect(lastReport()).toMatchObject({ repeat: 'all' });
  });

  it('applies desktop commands through the existing store methods', async () => {
    await store.playQueuedTrack(track, [track]);
    expect(command).toBeDefined();

    command!({ action: 'setVolume', volume: 0.3 });
    expect(store.volume).toBe(0.3);

    command!({ action: 'setShuffle', shuffle: true });
    await flush();
    expect(store.shuffle).toBe(true);

    // off → all → one in a single command, not one toggle at a time.
    command!({ action: 'setRepeat', repeat: 'one' });
    await flush();
    expect(store.repeat).toBe('one');

    command!({ action: 'setRepeat', repeat: 'off' });
    await flush();
    expect(store.repeat).toBe('off');
  });

  it('unsubscribes and clears the tick on destroy', () => {
    store.destroy();

    expect(cleanup).toHaveBeenCalledTimes(1);
    expect((store as unknown as { _mprisTimer: unknown })._mprisTimer).toBeNull();
  });
});

/** Tickets 17–19 — shared fixtures for the new player behaviours. */
describe('playback failures, prefetch and local play counts (tickets 17–19)', () => {
  const trackA: QueuedTrack = {
    id: 't1',
    url: 'url1',
    title: 'A',
    artist: 'X',
    duration: 100,
    cover_art: null,
    starred: null,
    track_gain: -6.0206,
    track_peak: 0.5,
  };
  const trackB: QueuedTrack = {
    id: 't2',
    url: 'url2',
    title: 'B',
    artist: 'Y',
    duration: 200,
    cover_art: null,
    starred: null,
  };

  const flush = () => new Promise<void>((r) => setTimeout(r, 0));
  const playbackToasts = (title: string) =>
    vi
      .mocked(mockShowToast)
      .mock.calls.map((c) => c[0] as { title?: string; message?: string; timeout?: number })
      .filter((t) => t.title === title);
  const recordCalls = () =>
    vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === 'record_playback');
  const prefetchOf = (s: PlayerStore) =>
    (s as unknown as { _prefetch: { id: string; url: string; server: string } | null })
      ._prefetch;
  const takePrefetch = (s: PlayerStore, t: QueuedTrack) =>
    (s as unknown as { takePrefetch(track: QueuedTrack): string | null }).takePrefetch(t);

  let store: PlayerStore;
  let audio: MockAudioController;

  /**
   * The core's decision about a failure, as this test wants it.
   *
   * **The rule is the core's** — which cause a failure is, and what to do
   * about it — and it is proved there (`playback_error.rs`). vitest cannot
   * call Rust, so the test *states* the decision here and the webview applies
   * it: what is under test is the webview's reaction, not the classification.
   */
  let decision: PlaybackDecision = {
    cause: 'unknown',
    action: 'skip',
    copy: 'Could not play this track',
  };

  beforeEach(() => {
    mockShowToast.mockClear();
    mockGoto.mockClear();
    vi.mocked(invoke).mockReset();
    fakeQueueApi.reset();
    decision = { cause: 'unknown', action: 'skip', copy: 'Could not play this track' };
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === 'classify_playback_failure') return decision;
      if (cmd === 'scrobble_threshold') return coreScrobbleThreshold(args);
      return null;
    });
    // Crossfade is not the subject here — keep it off so track changes are
    // plain cuts and only the assertions under test decide what happens.
    localStorage.clear();
    store = new PlayerStore();
    audio = new MockAudioController();
    store.init(audio);
  });

  describe('error classification reaches the user as fixed copy (ticket 19)', () => {
    it.each([
      ['missing', 'Track unavailable on server'],
      ['permission', 'Not allowed on this server'],
    ])('fails once with the fixed copy for %s (no retry, visible skip)', async (cause, copy) => {
      // The core decided: this track cannot be played, and the copy is fixed.
      decision = { cause, action: 'skip', copy };
      await store.playQueuedTrack(trackA, [trackA, trackB]);
      audio.emitError('whatever the failure was');
      await flush();

      expect(store.currentTrack?.id).toBe('t2'); // advanced
      expect(store.skippedTrackIds).toContain('t1'); // skip is visible
      const msgs = playbackToasts('Playback failed');
      expect(msgs.at(-1)?.message).toBe(`${copy} — skipping A`);
    });

    it('retries an undecodable file once as a server transcode, then skips', async () => {
      // The core decided: the format cannot be played, and the server may be
      // able to transcode it.
      decision = {
        cause: 'unsupported',
        action: 'retry_as_transcode',
        copy: "This format isn't supported",
      };
      await store.playQueuedTrack(trackA, [trackA, trackB]);
      audio.emitError('Media error 3');
      await flush();

      // Not skipped: the *file* is undecodable, the *track* is not given up on.
      expect(store.currentTrack?.id).toBe('t1');
      expect(store.skippedTrackIds).toEqual([]);
      expect(playbackToasts('Unsupported format').at(-1)?.message).toContain(
        'as a server transcode',
      );

      // The transcoded stream fails too → terminal for the track, visible skip.
      decision = {
        cause: 'unsupported',
        action: 'skip',
        copy: "This format isn't supported",
      };
      audio.emitError('Media error 3');
      await flush();
      expect(store.currentTrack?.id).toBe('t2');
      expect(store.skippedTrackIds).toContain('t1');
      expect(playbackToasts('Playback failed').at(-1)?.message).toBe(
        "This format isn't supported — skipping A",
      );
    });

    it('does not attempt a transcode the core did not ask for', async () => {
      // The core knows the machine is offline — there is nobody to transcode
      // for us — so it decided to skip rather than to retry as a transcode.
      decision = {
        cause: 'unsupported',
        action: 'skip',
        copy: "This format isn't supported",
      };
      await store.playQueuedTrack(trackA, [trackA, trackB]);
      audio.emitError('Media error 3');
      await flush();
      expect(playbackToasts('Unsupported format')).toHaveLength(0);
      expect(store.skippedTrackIds).toContain('t1');
    });

    it('retries an unrecognised failure once, then skips with generic copy', async () => {
      decision = { cause: 'unknown', action: 'retry', copy: 'Could not play this track' };
      await store.playQueuedTrack(trackA, [trackA, trackB]);
      audio.emitError('something peculiar happened');
      await flush();
      expect(store.currentTrack?.id).toBe('t1');
      expect(playbackToasts('Playback failed').at(-1)?.message).toBe('Retrying A');

      decision = { cause: 'unknown', action: 'skip', copy: 'Could not play this track' };
      audio.emitError('something peculiar happened');
      await flush();
      expect(store.currentTrack?.id).toBe('t2');
      expect(store.skippedTrackIds).toContain('t1');
      expect(playbackToasts('Playback failed').at(-1)?.message).toBe(
        'Could not play this track — skipping A',
      );
    });

    it('holds the queue instead of skipping when the server is unreachable', async () => {
      decision = {
        cause: 'unreachable',
        action: 'retry',
        copy: 'Server unreachable — will retry when online',
      };
      await store.playQueuedTrack(trackA, [trackA, trackB]);
      audio.emitError('Connection failed'); // retryable → first attempt retries
      await flush();
      expect(store.currentTrack?.id).toBe('t1');
      decision = {
        cause: 'unreachable',
        action: 'hold',
        copy: 'Server unreachable — will retry when online',
      };
      audio.emitError('Connection failed'); // second failure → hold, no skip
      await flush();

      expect(store.currentTrack?.id).toBe('t1');
      expect(store.skippedTrackIds).toEqual([]);
      expect(playbackToasts('Playback failed').at(-1)).toMatchObject({
        message: 'Server unreachable — will retry when online',
        timeout: 8000,
      });
    });

    it('hands off to sign-in when credentials are rejected (never retries)', async () => {
      decision = {
        cause: 'reauth',
        action: 'skip',
        copy: 'Sign-in expired — sign in again',
      };
      await store.playQueuedTrack(trackA, [trackA, trackB]);
      audio.emitPlay();
      const pauseSpy = vi.spyOn(audio, 'pause');
      audio.emitError('Authentication error: token expired');
      await flush();

      expect(mockGoto).toHaveBeenCalledWith('/login');
      expect(store.currentTrack?.id).toBe('t1');
      expect(pauseSpy).toHaveBeenCalled(); // stopped, not left running
      expect(store.skippedTrackIds).toEqual([]); // not "skipped" — signed out
      expect(playbackToasts('Sign-in expired')).toHaveLength(1);
      expect(playbackToasts('Sign-in expired')[0]?.timeout).toBe(8000);
      // Never a retry toast — retrying a rejected token would loop forever.
      expect(playbackToasts('Playback failed')).toHaveLength(0);
      pauseSpy.mockRestore();
    });

    it('never lets the raw failure text reach a toast', async () => {
      const raw = 'ECONNRESET while POSTing /rest/stream with token abc123';
      await store.playQueuedTrack(trackA, [trackA, trackB]);
      audio.emitError(raw);
      await flush();
      audio.emitError(raw);
      await flush();

      const seen = JSON.stringify(mockShowToast.mock.calls);
      expect(seen).not.toContain('ECONNRESET');
      expect(seen).not.toContain('abc123');
    });

    it('clears the skipped mark once the track plays again', async () => {
      decision = {
        cause: 'unsupported',
        action: 'retry_as_transcode',
        copy: "This format isn't supported",
      };
      await store.playQueuedTrack(trackA, [trackA, trackB]);
      audio.emitError('Media error 3'); // unsupported → one transcode retry
      await flush();
      decision = {
        cause: 'unsupported',
        action: 'skip',
        copy: "This format isn't supported",
      };
      audio.emitError('Media error 3'); // transcoded stream fails → skip + mark
      await flush();
      expect(store.skippedTrackIds).toContain('t1');

      await store.playQueuedTrack(trackA, [trackA, trackB]); // user retries it
      expect(store.skippedTrackIds).toEqual([]);
    });
  });

  describe('next-track prefetch (ticket 18)', () => {
    it('stays idle outside the window and resolves inside the last 20s', async () => {
      await store.playQueuedTrack(trackA, [trackA, trackB]);
      audio.emitPlay();
      audio.emitLoadedMetadata(100);

      audio.emitTimeUpdate(50); // 50s left — well outside the window
      await flush();
      expect(prefetchOf(store)).toBeNull();

      audio.emitTimeUpdate(81); // 19s left — inside it
      await flush();
      expect(prefetchOf(store)).toMatchObject({ id: 't2', url: 'url2' });
      // (Warming the shadow element itself is guarded by `typeof Audio` —
      // covered by the crossfade suite, which stubs `Audio`.)
    });

    it('serves the warm URL on the boundary instead of re-resolving', async () => {
      await store.playQueuedTrack(trackA, [trackA, trackB]);
      audio.emitPlay();
      audio.emitLoadedMetadata(100);
      audio.emitTimeUpdate(81);
      await flush();
      expect(prefetchOf(store)?.id).toBe('t2');

      const resolveSpy = vi.spyOn(store as never, 'resolvePlayUrl' as never);
      await store.playNext(); // boundary advance → playAtCurrent
      await flush();

      expect(resolveSpy).not.toHaveBeenCalled();
      expect(audio.src).toBe('url2');
      resolveSpy.mockRestore();
    });

    it('only serves its own track — a queue change invalidates the entry', async () => {
      await store.playQueuedTrack(trackA, [trackA, trackB]);
      audio.emitPlay();
      audio.emitLoadedMetadata(100);
      audio.emitTimeUpdate(81);
      await flush();

      expect(takePrefetch(store, trackB)).toBe('url2');
      expect(takePrefetch(store, { ...trackB, id: 't3', url: 'url3' })).toBeNull();
    });

    it('never serves a warm URL after a server switch', async () => {
      await store.playQueuedTrack(trackA, [trackA, trackB]);
      audio.emitPlay();
      audio.emitLoadedMetadata(100);
      audio.emitTimeUpdate(81);
      await flush();
      expect(takePrefetch(store, trackB)).toBe('url2');

      const before = auth.serverUrl;
      auth.serverUrl = 'https://other.example';
      try {
        expect(takePrefetch(store, trackB)).toBeNull();
      } finally {
        auth.serverUrl = before;
      }
    });

    it('does not prefetch while repeat is one (there is no next track)', async () => {
      await store.playQueuedTrack(trackA, [trackA, trackB]);
      audio.emitPlay();
      audio.emitLoadedMetadata(100);
      await store.toggleRepeat(); // off → all
      await store.toggleRepeat(); // all → one

      audio.emitTimeUpdate(81);
      await flush();
      expect(prefetchOf(store)).toBeNull();
    });
  });

  describe('local play recording (ticket 17)', () => {
    it('uses the threshold the core answers, not one computed in the webview', async () => {
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === 'scrobble_threshold') return 80;
        return null;
      });
      await store.playQueuedTrack(trackA, [trackA, trackB]);
      audio.emitLoadedMetadata(100);
      await flush();
      expect(vi.mocked(invoke)).toHaveBeenCalledWith('scrobble_threshold', { duration: 100 });

      audio.emitTimeUpdate(60); // under the core's 80s answer
      await flush();
      expect(recordCalls()).toHaveLength(0);

      audio.emitTimeUpdate(81);
      await flush();
      expect(recordCalls()).toHaveLength(1);
    });

    it('records once when the eligibility threshold is crossed', async () => {
      await store.playQueuedTrack(trackA, [trackA, trackB]);
      audio.emitLoadedMetadata(100);

      audio.emitTimeUpdate(40); // under half the duration — not yet a play
      await flush();
      expect(recordCalls()).toHaveLength(0);

      audio.emitTimeUpdate(51); // crosses min(50, 240) → record
      await flush();
      expect(recordCalls()).toHaveLength(1);
      expect(recordCalls()[0]?.[1]).toMatchObject({
        trackId: 't1',
        duration: 100,
        position: 51,
      });

      audio.emitTimeUpdate(99); // later crossings never double-count
      await flush();
      expect(recordCalls()).toHaveLength(1);
    });

    it('records again when the same track is played again', async () => {
      await store.playQueuedTrack(trackA, [trackA, trackB]);
      audio.emitLoadedMetadata(100);
      audio.emitTimeUpdate(51);
      await flush();
      expect(recordCalls()).toHaveLength(1);

      await store.playQueuedTrack(trackA, [trackA, trackB]); // new session
      audio.emitLoadedMetadata(100);
      audio.emitTimeUpdate(51);
      await flush();
      expect(recordCalls()).toHaveLength(2);
    });

    it('keeps a recording failure quiet — logged through redaction, no throw', async () => {
      const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {});
      await store.playQueuedTrack(trackA, [trackA, trackB]);
      audio.emitLoadedMetadata(100);

      vi.mocked(invoke).mockRejectedValue(new Error('db is locked (secret detail)'));
      audio.emitTimeUpdate(51);
      await flush();

      expect(errSpy).toHaveBeenCalledWith(
        'record_playback failed:',
        expect.stringContaining('db is locked'),
      );
      expect(recordCalls()).toHaveLength(1); // the attempt was made…
      errSpy.mockRestore();
      // …and playback carried on unaffected (queue still playable).
      expect(store.currentTrack?.id).toBe('t1');
    });
  });
});

/**
 * 19f-d-3 — the player against a controller that joins its own tracks.
 *
 * The engine's seams, crossfades and ReplayGain all happen inside its pipeline,
 * so the player's job changes shape: it *hands the next track over* instead of
 * warming a shadow element, it follows a track change that arrived without a
 * load, and it must stop applying the gain the engine applies itself. Each of
 * those has a silent failure mode — a gain applied twice, two fades layered over
 * one boundary, a scrobble filed under the wrong id — which is why they are
 * pinned here rather than left to be heard.
 */
class MockEngineController extends MockAudioController {
  readonly appliesReplayGain = true;
  readonly handlesTransitions = true;
  queueNextCalls: Array<{ url: string; transition: string; seconds: number; gain: unknown }> = [];
  clearNextCalls = 0;
  replayGainCalls: EngineReplayGain[] = [];
  failNextQueue = false;
  /** Every call that crosses the contract, in order (gain-before-load checks). */
  order: string[] = [];
  private _trackChange: ((generation: number) => void) | null = null;

  constructor() {
    // The engine has no rate control (ticket 57): a controller that can't apply
    // a rate must never be asked to.
    super({ supportsPlaybackRate: false });
  }

  setSrc(url: string) {
    this.order.push(`src:${url}`);
    super.setSrc(url);
  }

  setReplayGain(settings: EngineReplayGain) {
    this.order.push(`gain:${settings.gainDb}`);
    this.replayGainCalls.push(settings);
  }

  async queueNext(url: string, transition: string, seconds: number, gain: EngineReplayGain) {
    this.order.push(`next:${url}`);
    if (this.failNextQueue) {
      this.failNextQueue = false;
      throw new Error('queue failed');
    }
    this.queueNextCalls.push({ url, transition, seconds, gain });
  }

  async clearNext() {
    this.clearNextCalls += 1;
  }

  onTrackChange(cb: (generation: number) => void) {
    this._trackChange = cb;
    return () => {
      this._trackChange = null;
    };
  }

  emitTrackChange(generation = 2) {
    this._trackChange?.(generation);
  }
}

describe('engine controller hand-off (19f-d-3)', () => {
  /** The core's answers, per track — fixtures, not the rule. */
  const FIRST_TRACK_GAIN = {
    gain_db: -6.0206,
    preamp_db: 0,
    peak: 0.5,
    prevent_clip: true,
    linear_gain: 0.5,
  };
  const SECOND_TRACK_GAIN = {
    gain_db: -2.5,
    preamp_db: 0,
    peak: 1,
    prevent_clip: true,
    linear_gain: 0.75,
  };

  // Gain tags on the queued track, deliberately different from the playing
  // track's: the engine opens a queued stream at queue time, so the settings
  // that ride along must be the *queued* track's.
  const trackA: QueuedTrack = {
    id: 't1',
    url: 'url1',
    title: 'A',
    artist: 'X',
    duration: 100,
    cover_art: null,
    starred: null,
    track_gain: -6.0206,
    track_peak: 0.5,
  };
  const trackB: QueuedTrack = {
    id: 't2',
    url: 'url2',
    title: 'B',
    artist: 'Y',
    duration: 200,
    cover_art: null,
    starred: null,
    track_gain: -2.5,
    track_peak: 1,
  };
  const trackC: QueuedTrack = {
    id: 't3',
    url: 'url3',
    title: 'C',
    artist: 'Z',
    duration: 300,
    cover_art: null,
    starred: null,
  };

  const flush = () => new Promise<void>((r) => setTimeout(r, 0));
  const prefetchOf = (s: PlayerStore) =>
    (s as unknown as { _prefetch: { id: string; url: string; server: string } | null })._prefetch;
  const isCrossfading = (s: PlayerStore) =>
    (s as unknown as { _crossfading: boolean })._crossfading;
  const crossElOf = (s: PlayerStore) => (s as unknown as { _crossEl: unknown })._crossEl;
  const recordCalls = () =>
    vi
      .mocked(invoke)
      .mock.calls.filter(([cmd]) => cmd === 'record_playback')
      .map((c) => c[1] as { trackId: string; duration: number; position: number });

  let store: PlayerStore;
  let audio: MockEngineController;

  beforeEach(() => {
    mockShowToast.mockClear();
    vi.mocked(invoke).mockReset();
    fakeQueueApi.reset();
    // The ReplayGain rule is the core's, so the core answers it. The answers
    // are fixtures here — one per track, so that "the *next* track's own
    // gain" is still a thing the test can say — and what this block is about
    // is the webview handing the core's decision to the controller, not what
    // the decision is.
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === 'replay_gain_decision') {
        const trackId = (args as { trackId?: string } | undefined)?.trackId;
        const fixture = trackId === 't2' ? SECOND_TRACK_GAIN : FIRST_TRACK_GAIN;
        return fixture;
      }
      if (cmd === 'scrobble_threshold') return coreScrobbleThreshold(args);
      return null;
    });
    localStorage.clear();
    store = new PlayerStore();
    audio = new MockEngineController();
    store.init(audio);
  });

  /** Queue A+B, report playing, and let the first progress tick land. */
  const arm = async () => {
    await store.playQueuedTrack(trackA, [trackA, trackB]);
    audio.emitPlay();
    audio.emitLoadedMetadata(100);
  };

  it('advertises its own gain and transitions, and no rate', () => {
    expect(audio.appliesReplayGain).toBe(true);
    expect(audio.handlesTransitions).toBe(true);
    expect(store.supportsPlaybackRate).toBe(false);
  });

  it('tells the engine which track the gain belongs to, before opening it', async () => {
    await arm();

    // The element path has nowhere else to put ReplayGain: half the volume.
    // The engine path must not — that would apply the track's gain twice.
    expect(audio.lastVolume).toBe(1);
    expect(audio.replayGainCalls.at(-1)).toMatchObject({
      gainDb: -6.0206,
      preampDb: 0,
      peak: 0.5,
      preventClip: true,
    });
    const setGain = audio.order.indexOf('gain:-6.0206');
    expect(setGain).toBeGreaterThan(-1);
    // Applied when the engine *opens* a track, so it has to be there first.
    expect(setGain).toBeLessThan(audio.order.indexOf('src:url1'));
  });

  it('never asks a controller that cannot change rate to set one', async () => {
    await arm();
    store.setPlaybackRate(1.5);
    expect(audio.playbackRateCalls).toEqual([]);
  });

  it('hands the next track over in the lead window, with its own gain', async () => {
    await arm();

    audio.emitTimeUpdate(50); // 50s left: outside the 20s window
    await flush();
    expect(audio.queueNextCalls).toHaveLength(0);

    audio.emitTimeUpdate(81); // 19s left: inside it
    await flush();
    expect(audio.queueNextCalls).toEqual([
      {
        url: 'url2',
        transition: 'crossfade',
        seconds: 2,
        gain: { gainDb: -2.5, preampDb: 0, peak: 1, preventClip: true },
      },
    ]);
    expect(store.isNextTrackWarmed()).toBe(true);
    // The hand-off is the whole prefetch on this path: there is no element.
    expect(crossElOf(store)).toBeNull();
  });

  it('calls the boundary gapless when crossfade is off, and under reduced motion', async () => {
    localStorage.setItem('resonance.crossfade_seconds', '0');
    await arm();
    audio.emitTimeUpdate(81);
    await flush();
    expect(audio.queueNextCalls[0]).toMatchObject({ transition: 'gapless', seconds: 0 });

    // Reduced motion has no voice inside the engine, so it is folded into the
    // transition the caller asks for rather than a bail-out.
    const originalWindow = globalThis.window;
    globalThis.window = {
      matchMedia: () => ({ matches: true }),
      // `init` installs its unload/visibility listeners on `window`.
      addEventListener: () => {},
      removeEventListener: () => {},
    } as unknown as Window & typeof globalThis;
    try {
      localStorage.setItem('resonance.crossfade_seconds', '5');
      const s = new PlayerStore();
      const c = new MockEngineController();
      s.init(c);
      await s.playQueuedTrack(trackA, [trackA, trackB]);
      c.emitPlay();
      c.emitLoadedMetadata(100);
      c.emitTimeUpdate(81);
      await flush();
      expect(c.queueNextCalls[0]).toMatchObject({ transition: 'gapless', seconds: 0 });
    } finally {
      globalThis.window = originalWindow;
    }
  });

  it('never starts a second, element-based crossfade', async () => {
    const originalAudio = globalThis.Audio;
    const play = vi.fn(async () => {});
    class FakeCrossAudio {
      src = '';
      currentTime = 0;
      volume = 1;
      preload = '';
      play = play;
      pause() {}
      removeAttribute() {}
    }
    globalThis.Audio = FakeCrossAudio as unknown as typeof Audio;
    localStorage.setItem('resonance.crossfade_seconds', '5');
    try {
      const s = new PlayerStore();
      const c = new MockEngineController();
      s.init(c);
      await s.playQueuedTrack(trackA, [trackA, trackB]);
      c.emitPlay();
      c.emitLoadedMetadata(100);
      c.emitTimeUpdate(98); // 2s left: the element path would start fading here
      await flush();

      expect(play).not.toHaveBeenCalled();
      expect(isCrossfading(s)).toBe(false);
      expect(crossElOf(s)).toBeNull();
      // The engine owns the boundary instead.
      expect(c.queueNextCalls).toHaveLength(1);
    } finally {
      globalThis.Audio = originalAudio;
    }
  });

  it('does not retry a refused hand-off on every progress tick', async () => {
    const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {});
    await arm();
    audio.failNextQueue = true;

    audio.emitTimeUpdate(81);
    await flush();
    expect(audio.queueNextCalls).toHaveLength(0);
    expect(prefetchOf(store)).toBeNull();

    audio.emitTimeUpdate(82);
    audio.emitTimeUpdate(83);
    await flush();
    // A failed `queueNext` is a real fetch and probe: retrying it per tick would
    // be a request storm. The boundary falls back to the `ended` path.
    expect(audio.queueNextCalls).toHaveLength(0);
    expect(errSpy).toHaveBeenCalled();
    errSpy.mockRestore();
  });

  it('follows a track change the controller made itself — no load, no second hand-off', async () => {
    await arm();
    audio.emitTimeUpdate(81);
    await flush();
    const srcBefore = audio.src;
    const clearBefore = audio.clearNextCalls;

    audio.emitTrackChange(2);
    await flush();

    expect(store.currentTrack?.id).toBe('t2');
    // The engine is already playing it: re-loading would restart the track.
    expect(audio.src).toBe(srcBefore);
    expect(store.isPlaying).toBe(true);
    // And the queue's copy of "next" is forgotten, not left to play again.
    expect(audio.clearNextCalls).toBe(clearBefore + 1);
    expect(audio.queueNextCalls).toHaveLength(1);
  });

  it('files the finished track\'s play, never the arriving one', async () => {
    await arm();
    audio.emitTimeUpdate(60); // crosses the threshold → t1 recorded
    await flush();
    expect(recordCalls().map((c) => c.trackId)).toEqual(['t1']);

    audio.emitTrackChange(2);
    await flush();

    // Still exactly one record, still t1. The seam has to settle the finished
    // track's accounts *before* the new session can claim them.
    expect(recordCalls().map((c) => c.trackId)).toEqual(['t1']);
    expect(store.currentTrack?.id).toBe('t2');
  });

  it('stops when the engine outran the queue and nothing follows', async () => {
    await arm();
    audio.emitTimeUpdate(81);
    await flush();

    await store.removeFromQueue(1); // the fading-in track is removed mid-fade
    audio.emitTrackChange(2);
    await flush();

    // There is no state in which "playing a track the queue does not contain"
    // renders correctly, so the honest answer is silence.
    expect(store.isPlaying).toBe(false);
    expect(audio.src).toBe('url1');
  });

  it('re-loads the queue\'s own next when it changed under the engine', async () => {
    await store.playQueuedTrack(trackA, [trackA, trackB, trackC]);
    audio.emitPlay();
    audio.emitLoadedMetadata(100);
    audio.emitTimeUpdate(81);
    await flush();
    expect(prefetchOf(store)?.id).toBe('t2');

    await store.removeFromQueue(1); // t2 removed while the engine was fading into it
    audio.emitTrackChange(2);
    await flush();

    // The listener asked for t3, so t3 is what plays — via a proper load, which
    // abandons the fade. A cut is the right sound for "not what I chose".
    expect(store.currentTrack?.id).toBe('t3');
    expect(audio.src).toBe('url3');
  });

  it('forgets the queued next when the queue is edited', async () => {
    await arm();
    audio.emitTimeUpdate(81);
    await flush();
    const clearBefore = audio.clearNextCalls;

    await store.removeFromQueue(1); // the queued next is gone from the queue
    expect(audio.clearNextCalls).toBe(clearBefore + 1);
  });

  it('re-resolves the gain when the controller is swapped', async () => {
    // Element first: the gain is folded into its volume.
    const webview = new MockAudioController();
    const s = new PlayerStore();
    s.init(webview);
    await s.playQueuedTrack(trackA, [trackA, trackB]);
    expect(webview.lastVolume).toBeCloseTo(0.5, 4);

    const engine = new MockEngineController();
    s.setController(engine);
    await flush();

    // The swap must not change the loudness: the fold is dropped and the engine
    // is told the same track's decision instead.
    expect(engine.lastVolume).toBe(1);
    expect(engine.replayGainCalls.at(-1)).toMatchObject({ gainDb: -6.0206, peak: 0.5 });
  });
});

describe('jukebox output through the public player API', () => {
  it('routes transport controls through the remote output and stops polling on local switch', async () => {
    const previousServerUrl = auth.serverUrl;
    const calls: Array<Record<string, unknown>> = [];
    vi.mocked(invoke).mockImplementation(async (cmd, args) => {
      if (cmd === 'classify_playback_failure') return null;
      if (cmd === 'jukebox_control') {
        const payload = (args ?? {}) as Record<string, unknown>;
        calls.push({ cmd, ...payload });
        return {
          current_index: 0,
          playing: false,
          gain: 0.5,
          position_secs: 12,
          has_entries: true,
          entries: [{ id: 't1', title: 'Remote Track', duration: 180 }],
        };
      }
      return null;
    });
    auth.serverUrl = 'https://music.example.org';
    const store = new PlayerStore();
    const audio = new MockAudioController();
    store.init(audio);
    try {
      await expect(store.switchToJukebox()).resolves.toBe(true);
      expect(store.isJukeboxActive).toBe(true);
      expect(store.jukeboxStatus?.entries[0]?.title).toBe('Remote Track');
      expect(store.currentTrack?.id).toBe('t1');
      expect(store.currentTime).toBe(12);
      expect(store.outputTarget).toMatchObject({
        kind: 'jukebox',
        serverName: 'music.example.org',
      });

      store.togglePlay();
      await Promise.resolve();
      expect(calls).toContainEqual({ cmd: 'jukebox_control', action: 'start' });

      store.seek(30);
      expect(calls).toContainEqual({
        cmd: 'jukebox_control',
        action: 'skip',
        index: 0,
        offset: 30,
      });

      store.setVolume(0.25);
      await Promise.resolve();
      expect(calls).toContainEqual({ cmd: 'jukebox_control', action: 'setGain', gain: 0.25 });

      await store.addToQueue(makeTrack({ id: 't2' }));
      expect(calls).toContainEqual({ cmd: 'jukebox_control', action: 'add', songIds: ['t2'] });

      store.switchToLocal({ stopServer: true });
      expect(store.isJukeboxActive).toBe(false);
      expect(calls).toContainEqual({ cmd: 'jukebox_control', action: 'stop' });
    } finally {
      store.destroy();
      auth.serverUrl = previousServerUrl;
    }
  });
});
