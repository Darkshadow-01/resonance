import type { TrackRow } from '../services/types';
import { QueueManager, type QueuedTrack, type RepeatMode } from './queue_manager';
import { buildSubsonicUrl } from '../services/subsonic';
import type { AudioController, BufferedRange } from './audio_controller';
import {
  saveQueueState,
  loadQueueState,
  loadQueueTrackJson,
  pruneStaleQueueState,
} from '../services/queries';
import {
  getRestoreQueueOnStartup,
  getVolume,
  setVolumePreference,
  getPlaybackSpeed,
  setPlaybackSpeedPreference,
  VALID_SPEEDS,
  getMaxBitRate,
  getCrossfadeSeconds,
  getReplayGainMode,
} from '../services/prefs';
import { computeGainFactor } from '../services/replaygain';
import {
  isScrobbleEligible,
  notifyNowPlaying,
  submitScrobble,
  flushScrobbles,
} from '../services/scrobble';
import type { QueuedTrackDto } from '../services/types';
import { auth } from './auth.svelte';
import { downloads } from './downloads.svelte';
import { toast } from './toast.svelte';
import { getCoverArtUrl } from '../services/coverart';
import { redactAuthInText } from '../utils/redact';
import {
  installMediaSession,
  setMediaSessionMetadata,
  setMediaSessionPlaybackState,
} from '../services/media_session';

export type { RepeatMode, QueuedTrack } from './queue_manager';

function debounce(fn: () => void, ms: number): () => void {
  let id: ReturnType<typeof setTimeout> | null = null;
  return () => {
    if (id !== null) clearTimeout(id);
    id = setTimeout(() => {
      id = null;
      fn();
    }, ms);
  };
}

export interface PlaybackRouter {
  resolveSource(track: TrackRow): Promise<{ url: string; isLocal: boolean }>;
  toQueuedTrack(track: TrackRow): QueuedTrack;
}

export interface PlayerDependencies {
  queueManager?: QueueManager;
  playbackRouter?: PlaybackRouter;
}

export function createDefaultRouter(
  authStore: {
    serverUrl: string | null;
    username: string | null;
    token: string | null;
    salt: string | null;
  },
  downloadStore: { getFilePath(id: string): string | null },
): PlaybackRouter {
  const applyBitrate = (url: URL) => {
    const max = getMaxBitRate();
    if (max > 0) url.searchParams.set('maxBitRate', String(max));
    url.searchParams.set('format', 'raw');
    return url;
  };
  return {
    resolveSource: async (track: TrackRow) => {
      const localPath = downloadStore.getFilePath(track.id);
      if (localPath) return { url: `file://${localPath}`, isLocal: true };
      if (!authStore.serverUrl || !authStore.username || !authStore.token || !authStore.salt)
        return { url: '', isLocal: false };
      const url = applyBitrate(
        buildSubsonicUrl(
          authStore.serverUrl,
          'stream',
          authStore.username,
          authStore.token,
          authStore.salt,
        ),
      );
      url.searchParams.set('id', track.id);
      return { url: url.toString(), isLocal: false };
    },
    toQueuedTrack: (track: TrackRow): QueuedTrack => {
      let url = '';
      if (authStore.serverUrl && authStore.username && authStore.token && authStore.salt) {
        const u = applyBitrate(
          buildSubsonicUrl(
            authStore.serverUrl,
            'stream',
            authStore.username,
            authStore.token,
            authStore.salt,
          ),
        );
        u.searchParams.set('id', track.id);
        url = u.toString();
      }
      return {
        id: track.id,
        url,
        title: track.title,
        artist: track.artist ?? '',
        duration: track.duration,
        cover_art: track.cover_art,
        starred: track.starred,
        track_gain: track.track_gain,
        album_gain: track.album_gain,
        track_peak: track.track_peak,
        album_peak: track.album_peak,
      };
    },
  };
}

export class PlayerStore {
  currentTrack: QueuedTrack | null = $state(null);
  queue: QueuedTrack[] = $state([]);
  isPlaying: boolean = $state(false);
  volume: number = $state(1);
  playbackRate: number = $state(1);
  currentTime: number = $state(0);
  duration: number = $state(0);
  buffered: BufferedRange[] = $state([]);
  shuffle: boolean = $state(false);
  repeat: RepeatMode = $state('off');

  private audio: AudioController | null = null;
  private readonly qm: QueueManager;
  private readonly router: PlaybackRouter;
  private _debouncedPersist: () => void;
  private _flushPersist: () => void;
  private _onVisibilityChange: (() => void) | null = null;
  private _onBeforeUnload: ((e: BeforeUnloadEvent) => void) | null = null;
  private _scrobbleTrackId: string | null = null;
  private _scrobbleStartTimeMs = 0;
  private _scrobbleDone = false;
  private _errorRetried = false;
  private _stalledToastShown = false;
  private _mediaSessionCleanup: (() => void) | null = null;
  /** ReplayGain linear multiplier applied on top of user volume. */
  private _gainFactor = 1;
  /** Secondary HTMLAudioElement for equal-power crossfade (desktop only). */
  private _crossEl: HTMLAudioElement | null = null;
  private _crossfading = false;
  private _crossRaf = 0;

  constructor(deps: PlayerDependencies = {}) {
    this.qm = deps.queueManager ?? new QueueManager();
    this.router = deps.playbackRouter ?? createDefaultRouter(auth, downloads);

    const doPersist = () => this.persistQueue();
    this._debouncedPersist = debounce(doPersist, 300);
    this._flushPersist = () => {
      doPersist();
    };
  }

  init(controller: AudioController) {
    this.audio = controller;
    controller.onTimeUpdate((t) => {
      this.currentTime = t;
      this.maybeScrobble(t);
      this.maybeStartCrossfade(t);
    });
    controller.onLoadedMetadata((d) => {
      this.duration = d;
    });
    controller.onPlay(() => {
      this.isPlaying = true;
      setMediaSessionPlaybackState('playing');
    });
    controller.onPause(() => {
      this.isPlaying = false;
      setMediaSessionPlaybackState('paused');
    });
    controller.onEnded(() => {
      this.playNext();
    });
    controller.onProgress((buffered) => {
      this.buffered = buffered;
    });
    controller.onError((message) => {
      this._errorRetried = !this._errorRetried;
      if (this._errorRetried && this.currentTrack) {
        toast.showToast({
          type: 'error',
          title: 'Playback failed',
          message: `Retrying ${this.currentTrack.title}`,
        });
        void this.retryCurrentPlayback();
      } else {
        toast.showToast({
          type: 'error',
          title: 'Playback failed',
          message: message || 'Skipping to next track',
        });
        this._errorRetried = false;
        this.playNext();
      }
    });
    controller.onStalled(() => {
      if (this.isPlaying && !this._stalledToastShown) {
        this._stalledToastShown = true;
        toast.showToast({
          type: 'info',
          title: 'Buffering',
          message: 'Stream stalled, catching up…',
        });
        setTimeout(() => (this._stalledToastShown = false), 5000);
      }
    });

    this.qm.onChange(() => this._debouncedPersist());

    this._onVisibilityChange = () => {
      if (document.visibilityState === 'hidden') {
        this._flushPersist();
        void flushScrobbles();
      }
    };
    this._onBeforeUnload = () => {
      this._flushPersist();
      void flushScrobbles();
    };
    if (typeof document !== 'undefined') {
      document.addEventListener('visibilitychange', this._onVisibilityChange);
    }
    if (typeof window !== 'undefined') {
      window.addEventListener('beforeunload', this._onBeforeUnload);
    }

    this.setVolume(getVolume());

    this.setPlaybackRate(getPlaybackSpeed());

    this.updateGainForCurrent();

    if (getRestoreQueueOnStartup()) {
      this.restoreQueue();
    }

    this._mediaSessionCleanup = installMediaSession({
      play: () => this.audio?.play().catch(() => {}),
      pause: () => this.audio?.pause(),
      nextTrack: () => this.playNext(),
      previousTrack: () => this.playPrevious(),
      seekTo: (seconds: number) => this.seek(seconds),
    });
    this.updateMediaSession();
  }

  private updateMediaSession() {
    const t = this.currentTrack;
    if (!t) {
      setMediaSessionMetadata(null);
      setMediaSessionPlaybackState('none');
      return;
    }
    const artworkUrl = getCoverArtUrl(auth, t.cover_art, '300');
    setMediaSessionMetadata({
      title: t.title,
      artist: t.artist,
      artworkUrl,
    });
    setMediaSessionPlaybackState(this.isPlaying ? 'playing' : 'paused');
  }

  async playTrack(track: TrackRow, queue: TrackRow[] = []) {
    if (!this.audio) return;
    this.cancelCrossfade();

    const { url } = await this.router.resolveSource(track);
    const queuedTracks = (queue.length > 0 ? queue : [track]).map((t) =>
      this.router.toQueuedTrack(t),
    );
    const target = this.router.toQueuedTrack(track);
    target.url = url;
    this.qm.playTrack(target, queuedTracks);
    this.syncState();
    this.beginScrobbleSession(track.id);

    this.audio.setSrc(url);
    this.updateMediaSession();
    this.audio.play().catch(console.error);
  }

  /**
   * Re-resolve stream URL at play time (never trust a stored URL after
   * server switch / token rotation / restart). Falls back to stored URL
   * only for local file:// sources.
   */
  private async resolvePlayUrl(track: QueuedTrack): Promise<string> {
    if (track.url.startsWith('file://')) return track.url;
    try {
      const { url } = await this.router.resolveSource({
        id: track.id,
        title: track.title,
        duration: track.duration,
        album: null,
        artist: track.artist,
        track: 0,
        year: null,
        genre: null,
        cover_art: track.cover_art,
        size: null,
        bit_rate: null,
        path: null,
        album_id: null,
        artist_id: null,
        starred: null,
        track_gain: null,
        album_gain: null,
        track_peak: null,
        album_peak: null,
      } as TrackRow);
      if (url) {
        track.url = url;
        return url;
      }
    } catch {
      // fall through to stored URL
    }
    return track.url;
  }

  async playQueuedTrack(track: QueuedTrack, queue: QueuedTrack[] = []) {
    if (!this.audio) return;
    this.qm.playTrack(track, queue.length > 0 ? queue : [track]);
    await this.playAtCurrent(track);
  }

  private async retryCurrentPlayback() {
    const track = this.currentTrack;
    if (!track || !this.audio) return;
    try {
      const url = await this.resolvePlayUrl(track);
      this.audio.setSrc(url);
      await this.audio.play();
    } catch {
      toast.showToast({
        type: 'error',
        title: 'Playback failed',
        message: 'Skipping to next track',
      });
      this._errorRetried = false;
      this.playNext();
    }
  }

  async playLocalFile(filePath: string, title: string, artist: string) {
    if (!this.audio) return;
    this.cancelCrossfade();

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
    this.updateMediaSession();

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
      void this.playAtCurrent(next);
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
      void this.playAtCurrent(prev);
    }
  }

  /**
   * Play an already-queued track without rebuilding the queue.
   * next/prev/jump paths use this; playQueuedTrack is only for starting a new queue.
   */
  private async playAtCurrent(track: QueuedTrack) {
    if (!this.audio) return;
    this.cancelCrossfade();
    this.syncState();
    this.beginScrobbleSession(track.id);
    this.updateMediaSession();
    const url = await this.resolvePlayUrl(track);
    this.syncState();
    this.audio.setSrc(url);
    this.audio.play().catch(console.error);
  }

  toggleShuffle() {
    this.qm.toggleShuffle();
    this.shuffle = this.qm.shuffle;
    this.queue = this.qm.queue;
    if (this.qm.currentTrack) {
      this.currentTrack = this.qm.currentTrack;
      this.updateGainForCurrent();
    }
  }

  toggleRepeat() {
    this.qm.toggleRepeat();
    this.repeat = this.qm.repeat;
  }

  /** Equal-power fade on seek: dip to 0, seek, ramp back. */
  seek(time: number) {
    if (!this.audio) return;
    this.cancelCrossfade();
    const target = Math.max(0, Math.min(1, this.volume * this._gainFactor));
    const steps = 6;
    let i = 0;
    const down = () => {
      if (i >= steps) {
        this.audio?.seek(time);
        let j = 0;
        const up = () => {
          if (j >= steps) {
            this.applyVolume();
            return;
          }
          j++;
          this.audio?.setVolume((target * j) / steps);
          setTimeout(up, 16);
        };
        up();
        return;
      }
      i++;
      this.audio?.setVolume(target * (1 - i / steps));
      setTimeout(down, 16);
    };
    down();
  }

  setVolume(vol: number) {
    const clamped = Math.max(0, Math.min(1, vol));
    this.volume = clamped;
    this.applyVolume();
    setVolumePreference(clamped);
  }

  /** Recompute ReplayGain factor (call after mode change). */
  refreshReplayGain() {
    this.updateGainForCurrent();
  }

  private updateGainForCurrent() {
    const t = this.currentTrack;
    this._gainFactor = computeGainFactor(getReplayGainMode(), t);
    this.applyVolume();
  }

  /** Push user volume × ReplayGain factor to the audio element. */
  private applyVolume() {
    if (!this.audio) return;
    this.audio.setVolume(Math.max(0, Math.min(1, this.volume * this._gainFactor)));
  }

  private maybeStartCrossfade(time: number) {
    if (this._crossfading || !this.isPlaying) return;
    const sec = getCrossfadeSeconds();
    if (sec <= 0) return;
    if (!Number.isFinite(this.duration) || this.duration <= sec + 0.5) return;
    const remaining = this.duration - time;
    if (remaining > sec) return;

    if (this.qm.repeat === 'one') return;
    const next = this.peekNextTrack();
    if (!next || !next.url) return;

    this.beginCrossfade(next, remaining);
  }

  private peekNextTrack(): QueuedTrack | null {
    const q = this.qm;
    if (q.queue.length === 0) return null;
    if (q.currentIndex !== -1 && q.currentIndex < q.queue.length - 1) {
      return q.queue[q.currentIndex + 1]!;
    }
    if (q.repeat === 'all' && q.queue.length > 0) {
      return q.queue[0]!;
    }
    return null;
  }

  private beginCrossfade(next: QueuedTrack, durationSec: number) {
    if (typeof Audio === 'undefined') return;
    this._crossfading = true;
    if (!this._crossEl) {
      this._crossEl = new Audio();
      this._crossEl.preload = 'auto';
    }
    const outEl = this._crossEl;
    // Re-resolve at fade start so a rotated token/server switch never plays a stale URL.
    // Start the volume ramp only after src is set (avoids ramping a silent element).
    void this.resolvePlayUrl(next).then((url) => {
      if (!this._crossfading || !url) {
        this._crossfading = false;
        return;
      }
      outEl.src = url;
      outEl.volume = 0;
      void outEl.play().catch(() => {
        this._crossfading = false;
      });

      const base = Math.max(0, Math.min(1, this.volume * this._gainFactor));
      const start = performance.now();
      const ms = Math.max(200, durationSec * 1000);

      const tick = (now: number) => {
        if (!this._crossfading) return;
        const t = Math.min(1, (now - start) / ms);
        const angle = (t * Math.PI) / 2;
        const outVol = Math.cos(angle);
        const inVol = Math.sin(angle);
        this.audio?.setVolume(base * outVol);
        outEl.volume = Math.max(0, Math.min(1, base * inVol));
        if (t < 1) {
          this._crossRaf = requestAnimationFrame(tick);
        } else {
          this.finishCrossfade(next, outEl);
        }
      };
      this._crossRaf = requestAnimationFrame(tick);
    });
  }

  private finishCrossfade(next: QueuedTrack, outEl: HTMLAudioElement) {
    const pos = outEl.currentTime;
    const resumeUrl = outEl.currentSrc || outEl.src || next.url;
    this.audio?.pause();
    if (this.audio) {
      this.audio.setSrc(resumeUrl);
      requestAnimationFrame(() => {
        this.audio?.seek(pos);
        this.applyVolume();
        this.audio?.play().catch(() => {});
      });
    }
    outEl.pause();
    outEl.removeAttribute('src');
    this._crossfading = false;
    this._crossRaf = 0;

    this.qm.next();
    this.syncState();
    this.beginScrobbleSession(next.id);
    this.updateMediaSession();
  }

  private cancelCrossfade() {
    if (this._crossRaf) cancelAnimationFrame(this._crossRaf);
    this._crossRaf = 0;
    if (this._crossfading) {
      this._crossfading = false;
      this._crossEl?.pause();
      this._crossEl?.removeAttribute('src');
      this.applyVolume();
    }
  }

  setPlaybackRate(rate: number) {
    const valid = VALID_SPEEDS.includes(rate) ? rate : 1;
    if (this.audio) {
      this.audio.setPlaybackRate(valid);
    }
    this.playbackRate = valid;
    setPlaybackSpeedPreference(valid);
  }

  removeFromQueue(index: number) {
    if (index < 0 || index >= this.qm.queue.length) return;
    const removingCurrent = index === this.qm.currentIndex;
    this.qm.removeFromQueue(index);
    if (removingCurrent && this.qm.currentTrack) {
      // Removed the playing track: jump audio to the track now under the cursor.
      void this.playAtCurrent(this.qm.currentTrack);
    } else if (removingCurrent) {
      // Queue now empty: stop playback.
      this.cancelCrossfade();
      this.audio?.pause();
      this.currentTrack = null;
      this.isPlaying = false;
      this.updateMediaSession();
    }
    this.syncState();
  }

  moveTrack(fromIndex: number, toIndex: number) {
    this.qm.moveTrack(fromIndex, toIndex);
    this.syncState();
  }

  async addToQueue(track: TrackRow) {
    if (!this.audio) return;
    const { url } = await this.router.resolveSource(track);
    const queued = this.router.toQueuedTrack(track);
    queued.url = url;
    this.qm.addToQueue(queued);
    this.syncState();
  }

  clearQueue() {
    this.cancelCrossfade();
    if (this.audio) {
      this.audio.pause();
    }
    this.qm.clear();
    this.syncState();
    this.currentTrack = null;
    this.isPlaying = false;
    this.updateMediaSession();
  }

  async playTrackInQueue(index: number) {
    const track = this.qm.jumpTo(index);
    if (track) {
      await this.playAtCurrent(track);
    }
  }

  private beginScrobbleSession(trackId: string) {
    this._errorRetried = false;
    this._stalledToastShown = false;
    if (trackId === 'local') {
      this._scrobbleTrackId = null;
      return;
    }
    this._scrobbleTrackId = trackId;
    this._scrobbleStartTimeMs = Date.now();
    this._scrobbleDone = false;
    void notifyNowPlaying(trackId);
  }

  private maybeScrobble(positionSec: number) {
    if (!this._scrobbleTrackId || this._scrobbleDone) return;
    if (isScrobbleEligible(this.duration, positionSec)) {
      this._scrobbleDone = true;
      void submitScrobble(this._scrobbleTrackId, this._scrobbleStartTimeMs);
    }
  }

  private syncState() {
    this.queue = this.qm.queue;
    if (this.qm.currentTrack) {
      this.currentTrack = this.qm.currentTrack;
      this.updateGainForCurrent();
    }
  }

  private async persistQueue() {
    try {
      // Never persist stream URLs — they embed Subsonic auth query params (u/t/s).
      const tracks: QueuedTrackDto[] = this.qm.queue.map((t) => ({
        id: t.id,
        title: t.title,
        artist: t.artist,
        duration: t.duration,
        cover_art: t.cover_art,
        starred: t.starred,
      }));
      await saveQueueState(tracks, this.qm.currentIndex, this.qm.shuffle, this.qm.repeat);
    } catch (e) {
      console.error(
        'Failed to persist queue:',
        e instanceof Error ? redactAuthInText(e.message) : redactAuthInText(String(e)),
      );
    }
  }

  async restoreQueue() {
    try {
      const state = await loadQueueState();
      if (!state || state.tracks.length === 0) return;

      const rawJson = await loadQueueTrackJson();
      if (rawJson) {
        const prunedJson = await pruneStaleQueueState(rawJson);
        if (prunedJson !== rawJson) {
          const prunedTracks: QueuedTrackDto[] = JSON.parse(prunedJson);
          await saveQueueState(prunedTracks, state.index, state.shuffle, state.repeat_mode);
          state.tracks = prunedTracks;
        }
      }

      // Re-resolve stream sources at restore time (DTO has no url field).
      const validTracks: QueuedTrack[] = [];
      for (const t of state.tracks) {
        if (!t.id) continue;
        const { url } = await this.router.resolveSource({
          id: t.id,
          title: t.title,
          artist: t.artist,
          duration: t.duration,
          cover_art: t.cover_art,
          starred: t.starred,
        } as TrackRow);
        if (!url) continue;
        validTracks.push({
          id: t.id,
          url,
          title: t.title,
          artist: t.artist,
          duration: t.duration,
          cover_art: t.cover_art,
          starred: t.starred,
        });
      }

      if (validTracks.length === 0) return;

      const targetIndex = Math.min(Math.max(state.index, 0), validTracks.length - 1);

      this.qm.restore(validTracks, targetIndex, state.shuffle, state.repeat_mode as RepeatMode);

      this.shuffle = this.qm.shuffle;
      this.repeat = this.qm.repeat;
      this.syncState();
      this.updateMediaSession();
    } catch (e) {
      console.error(
        'Failed to restore queue:',
        e instanceof Error ? redactAuthInText(e.message) : redactAuthInText(String(e)),
      );
    }
  }

  destroy() {
    this._mediaSessionCleanup?.();
    this._mediaSessionCleanup = null;
    if (this._onVisibilityChange && typeof document !== 'undefined') {
      document.removeEventListener('visibilitychange', this._onVisibilityChange);
      this._onVisibilityChange = null;
    }
    if (this._onBeforeUnload && typeof window !== 'undefined') {
      window.removeEventListener('beforeunload', this._onBeforeUnload);
      this._onBeforeUnload = null;
    }
    this.audio?.pause();
  }
}

export const player = new PlayerStore();
