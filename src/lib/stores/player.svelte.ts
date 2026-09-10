import type { TrackRow } from '../services/types';
import { QueueManager, type QueuedTrack, type RepeatMode } from './queue_manager';
import { playbackRouter as defaultPlaybackRouter } from './playback_router';
import type { AudioController } from './audio_controller';

export type { RepeatMode, QueuedTrack } from './queue_manager';

export interface PlayerDependencies {
  queueManager?: QueueManager;
  playbackRouter?: {
    resolveSource(track: TrackRow): Promise<{ url: string; isLocal: boolean }>;
    toQueuedTrack(track: TrackRow): QueuedTrack;
  };
}

export class PlayerStore {
  currentTrack: QueuedTrack | null = $state(null);
  queue: QueuedTrack[] = $state([]);
  isPlaying: boolean = $state(false);
  volume: number = $state(1);
  currentTime: number = $state(0);
  duration: number = $state(0);
  shuffle: boolean = $state(false);
  repeat: RepeatMode = $state('off');

  private audio: AudioController | null = null;
  private readonly qm: QueueManager;
  private readonly router: {
    resolveSource(track: TrackRow): Promise<{ url: string; isLocal: boolean }>;
    toQueuedTrack(track: TrackRow): QueuedTrack;
  };

  constructor(deps: PlayerDependencies = {}) {
    this.qm = deps.queueManager ?? new QueueManager();
    this.router = deps.playbackRouter ?? defaultPlaybackRouter;
  }

  init(controller: AudioController) {
    this.audio = controller;
    controller.onTimeUpdate((t) => {
      this.currentTime = t;
    });
    controller.onLoadedMetadata((d) => {
      this.duration = d;
    });
    controller.onPlay(() => {
      this.isPlaying = true;
    });
    controller.onPause(() => {
      this.isPlaying = false;
    });
    controller.onEnded(() => {
      this.playNext();
    });
  }

  async playTrack(track: TrackRow, queue: TrackRow[] = []) {
    if (!this.audio) return;

    const { url } = await this.router.resolveSource(track);
    const queuedTracks = (queue.length > 0 ? queue : [track]).map((t) => this.router.toQueuedTrack(t));
    const target = this.router.toQueuedTrack(track);
    target.url = url;
    this.qm.playTrack(target, queuedTracks);
    this.syncState();

    this.audio.setSrc(url);
    this.audio.play().catch(console.error);
  }

  playQueuedTrack(track: QueuedTrack, queue: QueuedTrack[] = []) {
    if (!this.audio) return;
    this.qm.playTrack(track, queue.length > 0 ? queue : [track]);
    this.syncState();
    this.audio.setSrc(track.url);
    this.audio.play().catch(console.error);
  }

  async playLocalFile(filePath: string, title: string, artist: string) {
    if (!this.audio) return;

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

    this.audio.setSrc(`file://${filePath}`);
    this.audio.play().catch(console.error);
  }

  togglePlay() {
    if (!this.audio) return;
    if (this.isPlaying) {
      this.audio.pause();
    } else {
      this.audio.play().catch(console.error);
    }
  }

  playNext() {
    const next = this.qm.next();
    if (next) {
      this.playQueuedTrack(next);
    }
  }

  playPrevious(seekThreshold = 3) {
    if (!this.audio) return;

    if (this.audio.currentTime > seekThreshold) {
      this.audio.seek(0);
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
    this.audio?.seek(time);
  }

  setVolume(vol: number) {
    if (this.audio) {
      this.audio.setVolume(vol);
      this.volume = vol;
    }
  }

  removeFromQueue(index: number) {
    this.qm.removeFromQueue(index);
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
