import { describe, it, expect, beforeEach, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
}));

const mockShowToast = vi.hoisted(() => vi.fn());
vi.mock('./toast.svelte', () => ({
  toast: { showToast: mockShowToast },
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
import type { AudioController } from './audio_controller';
import { QueueManager, type QueuedTrack } from './queue_manager';
import type { TrackRow, QueueState } from '../services/types';
import { invoke } from '@tauri-apps/api/core';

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
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  private listeners: Record<string, ((...args: any[]) => void)[]> = {};

  setSrc(url: string) {
    this.src = url;
  }

  async play() {}

  pause() {}

  seek(time: number) {
    void time;
  }

  setVolume(vol: number) {
    this.lastVolume = vol;
  }

  setPlaybackRate(rate: number) {
    this.lastPlaybackRate = rate;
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
    expect(queued.url).toContain('stream');
  });

  it('toQueuedTrack returns empty URL when unauthenticated', () => {
    const authStore = { serverUrl: '', username: '', token: '', salt: '' };
    const downloadStore = { getFilePath: () => null };
    const router = createDefaultRouter(authStore, downloadStore);

    const queued = router.toQueuedTrack(makeTrack({ id: 't1' }));

    expect(queued.url).toBe('');
  });
});

describe('PlayerStore', () => {
  let store: PlayerStore;
  let audio: MockAudioController;

  beforeEach(() => {
    localStorage.clear();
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
    // First error: retries current track (async re-resolve)
    audio.emitError('Media error 4');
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
    // Second error: skip to next
    audio.emitError('Media error 4');
    await Promise.resolve();
    await Promise.resolve();
    expect(store.currentTrack?.id).toBe('t2');
    expect(mockShowToast).toHaveBeenCalledWith(
      expect.objectContaining({ message: 'Media error 4' }),
    );
  });

  describe('playTrack', () => {
    it('resolves source through injected PlaybackRouter', async () => {
      const router = new FakePlaybackRouter();
      const s = new PlayerStore({
        queueManager: new QueueManager(),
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
        queueManager: new QueueManager(),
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
        queueManager: new QueueManager(),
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
        queueManager: new QueueManager(),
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
        queueManager: new QueueManager(),
        playbackRouter: router,
      });

      await s.playTrack(makeTrack(), []);

      expect(router.resolveSourceCalls).toHaveLength(0);
    });
  });

  describe('injected QueueManager', () => {
    it('uses the injected QueueManager instance', async () => {
      const qm = new QueueManager();
      const s = new PlayerStore({ queueManager: qm });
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
        queueManager: new QueueManager(),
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
        queueManager: new QueueManager(),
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
        queueManager: new QueueManager(),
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
        queueManager: new QueueManager(),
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
      store.clearQueue();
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
      store.clearQueue();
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
      store.clearQueue();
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
      store.playNext();
      await Promise.resolve();
      await Promise.resolve();
      expect(store.currentTrack?.id).toBe('t2');
      expect(store.queue).toHaveLength(3);
    });

    it('repeated playNext walks queue without shrinking it', async () => {
      await store.playQueuedTrack(tracks[0]!, tracks);
      store.playNext();
      await Promise.resolve();
      await Promise.resolve();
      store.playNext();
      await Promise.resolve();
      await Promise.resolve();
      expect(store.currentTrack?.id).toBe('t3');
      expect(store.queue).toHaveLength(3);
    });
  });

  describe('removeFromQueue', () => {
    it('removing current track plays the next track', async () => {
      await store.playQueuedTrack(tracks[0]!, tracks);
      store.removeFromQueue(0);
      await Promise.resolve();
      await Promise.resolve();
      expect(store.currentTrack?.id).toBe('t2');
      expect(audio.src).toBe('url2');
      expect(store.queue).toHaveLength(2);
    });

    it('removing last remaining track stops playback', async () => {
      await store.playQueuedTrack(tracks[0]!, [tracks[0]!]);
      store.removeFromQueue(0);
      expect(store.currentTrack).toBeNull();
      expect(store.isPlaying).toBe(false);
      expect(store.queue).toHaveLength(0);
    });

    it('removing a non-current track keeps playing current', async () => {
      await store.playQueuedTrack(tracks[0]!, tracks);
      const srcBefore = audio.src;
      store.removeFromQueue(2);
      expect(store.currentTrack?.id).toBe('t1');
      expect(audio.src).toBe(srcBefore);
      expect(store.queue).toHaveLength(2);
    });
  });

  describe('restoreQueue', () => {
    beforeEach(() => {
      vi.mocked(invoke).mockReset();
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
      expect(s.queue[0]?.url).toBe('http://s/t1');
      expect(s.currentTrack?.id).toBe('t2');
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
      expect(s.queue[0]?.url).toBe('http://s/t1');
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
  });
});
