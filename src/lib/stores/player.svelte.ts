import type { TrackRow } from '../services/types';
import { QueueManager, type QueuedTrack, type RepeatMode } from './queue_manager';
import { playbackRouter } from './playback_router';

export type { RepeatMode, QueuedTrack } from './queue_manager';

export class PlayerStore {
  currentTrack: QueuedTrack | null = $state(null);
  queue: QueuedTrack[] = $state([]);
  isPlaying: boolean = $state(false);
  volume: number = $state(1);
  currentTime: number = $state(0);
  duration: number = $state(0);
  shuffle: boolean = $state(false);
  repeat: RepeatMode = $state('off');

  audioElement: HTMLAudioElement | null = null;
  private qm = new QueueManager();

  init(audio: HTMLAudioElement) {
    this.audioElement = audio;

    audio.addEventListener('timeupdate', () => {
      this.currentTime = audio.currentTime;
    });

    audio.addEventListener('loadedmetadata', () => {
      this.duration = audio.duration;
    });

    audio.addEventListener('play', () => {
      this.isPlaying = true;
    });

    audio.addEventListener('pause', () => {
      this.isPlaying = false;
    });

    audio.addEventListener('ended', () => {
      this.playNext();
    });
  }

  async playTrack(track: TrackRow, queue: TrackRow[] = []) {
    if (!this.audioElement) return;

    const queuedTracks = queue.map((t) => playbackRouter.toQueuedTrack(t));
    const target = playbackRouter.toQueuedTrack(track);
    this.qm.playTrack(target, queuedTracks);
    this.syncState();

    const { url } = await playbackRouter.resolveSource(track);
    this.audioElement.src = url;
    this.audioElement.play().catch(console.error);
  }

  playQueuedTrack(track: QueuedTrack, queue: QueuedTrack[] = []) {
    if (!this.audioElement) return;
    this.qm.playTrack(track, queue.length > 0 ? queue : [track]);
    this.syncState();
    this.audioElement.src = playbackRouter.resolveQueuedSource(track);
    this.audioElement.play().catch(console.error);
  }

  async playLocalFile(filePath: string, title: string, artist: string) {
    if (!this.audioElement) return;

    const queuedTrack: QueuedTrack = {
      id: 'local',
      url: `file://${filePath}`,
      title,
      artist,
      duration: 0,
      cover_art: null,
      starred: null,
    };

    this.qm.playTrack(queuedTrack, [queuedTrack]);
    this.syncState();

    this.audioElement.src = `file://${filePath}`;
    this.audioElement.play().catch(console.error);
  }

  togglePlay() {
    if (!this.audioElement) return;
    if (this.isPlaying) {
      this.audioElement.pause();
    } else {
      this.audioElement.play().catch(console.error);
    }
  }

  playNext() {
    const next = this.qm.next();
    if (next) {
      this.playQueuedTrack(next);
    }
  }

  playPrevious(seekThreshold = 3) {
    if (!this.audioElement) return;

    if (this.audioElement.currentTime > seekThreshold) {
      this.audioElement.currentTime = 0;
      return;
    }

    const prev = this.qm.prev();
    if (prev) {
      this.playQueuedTrack(prev);
    }
  }

  toggleShuffle() {
    this.qm.toggleShuffle();
    this.shuffle = this.qm.shuffle;
    this.queue = this.qm.queue;
    if (this.qm.currentTrack) {
      this.currentTrack = this.qm.currentTrack;
    }
  }

  toggleRepeat() {
    this.qm.toggleRepeat();
    this.repeat = this.qm.repeat;
  }

  seek(time: number) {
    if (this.audioElement) {
      this.audioElement.currentTime = time;
    }
  }

  setVolume(vol: number) {
    if (this.audioElement) {
      this.audioElement.volume = vol;
      this.volume = vol;
    }
  }

  removeFromQueue(index: number) {
    this.qm.removeFromQueue(index);
    this.syncState();
  }

  reorderQueue(from: number, to: number) {
    this.qm.reorderQueue(from, to);
    this.syncState();
  }

  private syncState() {
    this.queue = this.qm.queue;
    if (this.qm.currentTrack) {
      this.currentTrack = this.qm.currentTrack;
    }
  }
}

export const player = new PlayerStore();
