import { describe, it, expect, beforeEach } from 'vitest';
import { PlayerStore } from './player.svelte';
import type { AudioController } from './audio_controller';
import { QueueManager, type QueuedTrack } from './queue_manager';
import type { TrackRow } from '../services/types';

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
    void vol;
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
}

describe('PlayerStore', () => {
  let store: PlayerStore;
  let audio: MockAudioController;

  beforeEach(() => {
    store = new PlayerStore();
    audio = new MockAudioController();
    store.init(audio);
  });

  it('starts paused', () => {
    expect(store.isPlaying).toBe(false);
  });

  it('sets src when playQueuedTrack is called', () => {
    const track: QueuedTrack = {
      id: 't1',
      url: 'http://example.com/stream?id=t1',
      title: 'Song',
      artist: 'Artist',
      duration: 180,
      cover_art: null,
      starred: null,
    };
    store.playQueuedTrack(track, [track]);
    expect(audio.src).toBe('http://example.com/stream?id=t1');
    expect(store.currentTrack?.id).toBe('t1');
  });

  it('advances to next track on ended', () => {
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
    store.playQueuedTrack(tracks[0]!, tracks);
    audio.emitEnded();
    expect(store.currentTrack?.id).toBe('t2');
  });

  it('does not advance past end of queue', () => {
    const track: QueuedTrack = {
      id: 't1',
      url: 'url1',
      title: 'A',
      artist: 'X',
      duration: 100,
      cover_art: null,
      starred: null,
    };
    store.playQueuedTrack(track, [track]);
    audio.emitEnded();
    expect(store.currentTrack?.id).toBe('t1');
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
    it('uses the injected QueueManager instance', () => {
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
      s.playQueuedTrack(track, [track]);

      expect(qm.queue).toHaveLength(1);
      expect(qm.currentTrack?.id).toBe('t1');
    });
  });
});
