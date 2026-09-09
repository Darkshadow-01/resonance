import { describe, it, expect, beforeEach } from 'vitest';
import { PlayerStore } from './player.svelte';
import type { AudioController } from './audio_controller';
import type { QueuedTrack } from './queue_manager';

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
});
