import type { TrackRow } from '../services/types';
import { QueueManager, type QueuedTrack, type RepeatMode } from './queue_manager';
import { buildSubsonicUrl, buildStreamUrl, TRANSCODE_FALLBACK_BITRATE } from '../services/subsonic';
import {
  NativeAudioController,
  type AudioController,
  type BufferedRange,
  type TransitionName,
} from './audio_controller';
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
import { computeGainFactor, engineReplayGain, NO_REPLAY_GAIN } from '../services/replaygain';
import {
  isScrobbleEligible,
  notifyNowPlaying,
  submitScrobble,
  flushScrobbles,
} from '../services/scrobble';
import { recordLocalPlay } from '../services/play_stats';
import {
  classifyPlaybackError,
  PLAYBACK_COPY,
  RETRYABLE,
  type PlaybackCause,
} from '../services/playback_errors';
import { recordPlaybackError, recordQueueRestore, recordStreamStart } from '../services/metrics';
import type { QueuedTrackDto } from '../services/types';
import { auth } from './auth.svelte';
import { downloads } from './downloads.svelte';
import { toast } from './toast.svelte';
import { getCoverArtUrl, isTauri } from '../services/coverart';
import { sanitizeErrorMessage } from '../utils/redact';
import { invoke } from '@tauri-apps/api/core';
import {
  installMediaSession,
  setMediaSessionMetadata,
  setMediaSessionPlaybackState,
} from '../services/media_session';
import { onMediaCommand, reportPlayback, type MediaCommand } from '../services/mpris';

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

/** Audio `play()` rejections always leave through the redaction choke point. */
function logPlaybackError(e: unknown): void {
  console.error('Playback failed:', sanitizeErrorMessage(e));
}

/**
 * Ticket 18 — a crossfade is motion: when the OS asks for reduced motion,
 * `maybeStartCrossfade` stays out and track changes become plain cuts.
 * Exported for the vinyl treatment (ticket 26), which gates its spin the
 * same way; the matching CSS media rule is the second line of defense.
 */
export function prefersReducedMotion(): boolean {
  return (
    typeof window !== 'undefined' &&
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches
  );
}

/**
 * Ticket 18 — how far ahead of the boundary the next track is resolved and
 * its bytes warmed into the shadow element (short tracks start at play time).
 *
 * The same window is what hands the next track to the **engine** (19f-d-3), and
 * the two uses have the same requirement: the hand-off must land before the
 * boundary. That is why this constant has to stay above the longest crossfade a
 * listener can pick (`VALID_CROSSFADE_SECONDS` tops out at 10 s) — a lead of five
 * seconds would mean the engine is told about the next track *after* its fade
 * should have started, and the fade would silently become a seam.
 */
const PREFETCH_LEAD_SEC = 20;

export interface PlaybackRouter {
  /**
   * Resolve a playable source for a track.
   *
   * `opts.transcode` forces the *server* transcode path even for a downloaded
   * file: the fallback exists because the bytes on disk could not be decoded, so
   * the local copy is exactly what cannot be used.
   */
  resolveSource(
    track: TrackRow,
    opts?: { transcode?: boolean },
  ): Promise<{ url: string; isLocal: boolean }>;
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
  /**
   * Format/bitrate exclusivity: a Subsonic server that receives `format=raw`
   * serves the original file and ignores `maxBitRate`, so the two must never
   * ride together — 0 (original quality) → `format=raw` only, N > 0 →
   * `maxBitRate=N` only. Only the non-Tauri fallback needs this written into
   * the URL; the `stream://` path carries `maxBitRate` alone and Rust applies
   * the identical rule when it mints
   * (subsonic_client::mint_stream_url → `&format=raw` iff maxBitRate absent).
   *
   * The transcode format is named (`mp3`) whenever a cap or a fallback is in
   * play: a server asked for `maxBitRate` alone transcodes to *its own*
   * configured default, which can be Opus — a codec this build cannot decode.
   */
  const applyBitrate = (url: URL, transcode = false) => {
    const max = getMaxBitRate();
    url.searchParams.delete('format');
    url.searchParams.delete('maxBitRate');
    if (transcode) {
      url.searchParams.set('format', 'mp3');
      url.searchParams.set('maxBitRate', String(TRANSCODE_FALLBACK_BITRATE));
    } else if (max > 0) {
      url.searchParams.set('maxBitRate', String(max));
      url.searchParams.set('format', 'mp3');
    } else {
      url.searchParams.set('format', 'raw');
    }
    return url;
  };

  /**
   * Remote (non-local) stream URL for a track, or '' when unauthenticated.
   *
   * In Tauri — the product — this is the credential-free
   * `stream://localhost/<id>[?maxBitRate=N]`: `u`/`t`/`s` never enter a
   * stream URL, the DOM, `<audio src>`, a queue record, or a log line; Rust
   * re-parses the URL, takes the server host from `AuthState` and signs the
   * upstream request itself (stream_protocol.rs). The direct credentialed
   * URL survives only as the fallback for unit tests and plain browsers,
   * where no custom protocol is registered.
   */
  const remoteStreamUrl = (trackId: string, transcode = false): string => {
    if (!authStore.serverUrl || !authStore.username || !authStore.token || !authStore.salt)
      return '';
    if (isTauri()) return buildStreamUrl(trackId, getMaxBitRate(), transcode);
    const url = applyBitrate(
      buildSubsonicUrl(
        authStore.serverUrl,
        'stream',
        authStore.username,
        authStore.token,
        authStore.salt,
      ),
      transcode,
    );
    url.searchParams.set('id', trackId);
    return url.toString();
  };

  return {
    resolveSource: async (track: TrackRow, opts: { transcode?: boolean } = {}) => {
      const transcode = opts.transcode === true;
      // A transcode fallback deliberately bypasses the local copy: the download
      // is the very file that could not be decoded.
      if (!transcode) {
        const localPath = downloadStore.getFilePath(track.id);
        if (localPath) return { url: `file://${localPath}`, isLocal: true };
      }
      return { url: remoteStreamUrl(track.id, transcode), isLocal: false };
    },
    toQueuedTrack: (track: TrackRow): QueuedTrack => {
      return {
        id: track.id,
        url: remoteStreamUrl(track.id),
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
  /**
   * Mirrors the active AudioController's capabilities. The UI must use these
   * to disable controls honestly (with an accessible explanation) instead of
   * showing controls that silently do nothing on the native path.
   */
  supportsVolume: boolean = $state(true);
  supportsPlaybackRate: boolean = $state(true);
  /**
   * Ticket 19 — tracks playback gave up on this session (unrecoverable
   * error). Surfaced as a "Skipped" badge in the queue so a skip is never
   * silent; cleared when the track starts playing again or the queue is
   * cleared.
   */
  skippedTrackIds: string[] = $state([]);
  /**
   * Ticket 42 — playback-boundary state, surfaced in Now Playing instead of
   * being a silent background behavior (brief §7 "Crossfade/preload state").
   *
   * `nextTrackWarmed` is a *flag*, not the truth: `_prefetch` is a plain
   * field, so components pair this flag with `isNextTrackWarmed()`, which
   * re-checks the live queue. A queue edit therefore can't leave a stale
   * "warmed" readout on screen.
   */
  nextTrackWarmed: boolean = $state(false);
  /**
   * A crossfade attempt failed and is suppressed until the next track change
   * (`_crossfadeBlocked`). Mirrored so the UI can *state* the condition —
   * ticket 19's rule is that nothing about playback is silent.
   */
  crossfadeBlocked: boolean = $state(false);

  private audio: AudioController | null = null;
  /** Unsubscribers for the listeners on the currently bound controller. */
  private _audioCleanup: Array<() => void> = [];
  /** Monotonic id so a superseded controller swap can't finish its restore. */
  private _controllerSeq = 0;
  private readonly qm: QueueManager;
  private readonly router: PlaybackRouter;
  private _debouncedPersist: () => void;
  private _flushPersist: () => void;
  private _onVisibilityChange: (() => void) | null = null;
  private _onBeforeUnload: ((e: BeforeUnloadEvent) => void) | null = null;
  private _scrobbleTrackId: string | null = null;
  private _scrobbleStartTimeMs = 0;
  private _scrobbleDone = false;
  /** Ticket 17 — local play recorded once for the current track/session. */
  private _playRecorded = false;
  /**
   * Ticket 18 — pre-resolved next-track URL. Keyed by track id (a queue
   * change misses on id) and by server identity (a server switch must never
   * hand the old host's URL to the new server's play path).
   */
  private _prefetch: { id: string; url: string; server: string } | null = null;
  private _errorRetried = false;
  /**
   * The codec fallback budget, kept separate from `_errorRetried` on purpose: a
   * network retry and a "this build cannot decode the file" retry are different
   * attempts, and sharing one flag would let either consume the other. Cleared
   * with the track context (`beginScrobbleSession`).
   */
  private _errorTranscoded = false;
  /**
   * Ticket 40 — press → first audible sample. Armed when a new source is set
   * (`setAudioSrc`) and consumed by the first `onPlay` for that source, so a
   * later resume-from-pause (which also fires `onPlay`) is not counted as a
   * start. `null` means "no source awaiting its first audio".
   */
  private _streamStartAt: number | null = null;
  private _stalledToastShown = false;
  private _mediaSessionCleanup: (() => void) | null = null;
  /** MPRIS: unsubscribe from desktop media commands + the position tick. */
  private _mprisCleanup: (() => void) | null = null;
  private _mprisTimer: ReturnType<typeof setInterval> | null = null;
  /** Set by `seek()`, consumed by the next `reportMpris()` as `seeked`. */
  private _mprisSeeked = false;
  /** ReplayGain linear multiplier applied on top of user volume. */
  private _gainFactor = 1;
  /** Secondary HTMLAudioElement for equal-power crossfade (desktop only). */
  private _crossEl: HTMLAudioElement | null = null;
  private _crossfading = false;
  private _crossRaf = 0;
  /** Set when a crossfade attempt failed — blocks retry spam until track change. */
  private _crossfadeBlocked = false;
  /** Log the "crossfade unsupported" line once per store instance. */
  private _crossfadeUnsupportedLogged = false;
  /**
   * The next track's id when handing it to the engine failed (19f-d-3). Its
   * `queueNext` fetches and probes the track, so a failure must not be retried on
   * every 200 ms tick for the rest of the track — cleared with the track context.
   */
  private _queueNextFailedFor: string | null = null;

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
    this.bindController(controller);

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
      // Ticket 40 — queue restore latency: startup call site only, measured
      // to the moment `restoreQueue` settles (it never rejects).
      const restoreStartedAt = performance.now();
      void this.restoreQueue().finally(() =>
        recordQueueRestore(performance.now() - restoreStartedAt),
      );
    }

    this._mediaSessionCleanup = installMediaSession({
      play: () => this.audio?.play().catch(() => {}),
      pause: () => this.audio?.pause(),
      nextTrack: () => this.playNext(),
      previousTrack: () => this.playPrevious(),
      seekTo: (seconds: number) => this.seek(seconds),
    });

    // MPRIS: media keys / playerctl flow back in as typed commands, and the
    // ~1s tick keeps the D-Bus `Position` property moving while playing.
    this._mprisCleanup = onMediaCommand((command) => this.applyMediaCommand(command));
    if (isTauri()) {
      this._mprisTimer = setInterval(() => {
        if (this.isPlaying && this.currentTrack) this.reportMpris();
      }, 1000);
    }

    this.updateMediaSession();
  }

  /**
   * Bind one controller's events to this store (first `init` AND every
   * mobile↔desktop swap). The previous controller's subscriptions are dropped
   * first, so a swap can never leave two live controllers writing state.
   */
  private bindController(controller: AudioController) {
    for (const off of this._audioCleanup) off();
    this._audioCleanup = [];
    this.audio = controller;
    this.supportsVolume = controller.supportsVolume;
    this.supportsPlaybackRate = controller.supportsPlaybackRate;
    const on = (off: () => void) => this._audioCleanup.push(off);
    on(
      controller.onTimeUpdate((t) => {
        this.currentTime = t;
        this.maybeScrobble(t);
        this.maybePrefetch(t);
        this.maybeStartCrossfade(t);
      }),
    );
    on(
      controller.onLoadedMetadata((d) => {
        this.duration = d;
      }),
    );
    on(
      controller.onPlay(() => {
        this.isPlaying = true;
        this.recordStreamStartIfArmed();
        setMediaSessionPlaybackState('playing');
        this.reportMpris();
      }),
    );
    on(
      controller.onPause(() => {
        this.isPlaying = false;
        setMediaSessionPlaybackState('paused');
        this.reportMpris();
      }),
    );
    on(
      controller.onEnded(() => {
        // Safety net: a track that reached its end without a crossing
        // timeupdate still records its play (ticket 17).
        this.maybeRecordPlay(this.currentTime);
        this.playNext();
      }),
    );
    on(
      controller.onProgress((buffered) => {
        this.buffered = buffered;
      }),
    );
    on(
      controller.onError((message) => {
        // One funnel for every playback failure (ticket 19): classify →
        // retry once / reauth / fixed-copy toast + visible skip.
        this.handlePlaybackError(message);
      }),
    );
    on(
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
      }),
    );
    // A controller that joins its own tracks reports the boundary as a *track
    // change* rather than an end plus a load (19f-d-3). Optional: the HTML and
    // native controllers end and reload instead, and their `onEnded` above is
    // still the path that advances them.
    const offTrackChange = controller.onTrackChange?.((generation) =>
      this.handleTrackChange(generation),
    );
    if (offTrackChange) on(offTrackChange);
  }

  /**
   * Swap the audio backend when the viewport crosses 768px (native plugin ↔
   * `<audio>`), without re-running `init` — store-level state (queue,
   * persistence, visibility listeners, media session, MPRIS) stays installed
   * exactly once.
   *
   * Continuity: remember what was playing and where, pause the old
   * controller, rebind, then re-resolve the stream URL and restore position
   * (seek past half a second) / resume — best effort; every failure logs and
   * leaves the store paused at the old position. A `seq` guard stops a
   * superseded swap (resize back mid-restore) from applying its result.
   */
  setController(controller: AudioController) {
    const seq = ++this._controllerSeq;
    const wasPlaying = this.isPlaying;
    const resumeAt = this.currentTime;
    const track = this.currentTrack;

    // Old controller out: pause first (its listeners are still bound, so the
    // state settles), release its native handler (ticket 46 — otherwise the
    // swapped-out controller keeps receiving plugin state events), kill any
    // crossfade ramp, then rebind listeners.
    this.audio?.pause();
    this.audio?.dispose?.();
    this.isPlaying = false;
    this.cancelCrossfade();
    this.bindController(controller);
    // Re-resolve ReplayGain for the track that is playing: the new controller may
    // apply it itself (19f-d-3), and the swap must not change the loudness.
    this.updateGainForCurrent();
    this.setPlaybackRate(this.playbackRate);

    if (!track) {
      this.updateMediaSession();
      return;
    }

    void (async () => {
      try {
        // Re-resolve at swap time — never trust a stored URL (token rotation,
        // server switch), and `stream://` gets minted for the native path.
        const url = await this.resolvePlayUrl(track);
        if (seq !== this._controllerSeq) return;
        if (!(await this.setAudioSrc(url))) return; // already toasted
        if (seq !== this._controllerSeq) return;
        if (resumeAt > 0.5) this.audio?.seek(resumeAt);
        if (wasPlaying) await this.audio?.play();
        if (seq !== this._controllerSeq) return;
        this.updateMediaSession();
      } catch (e) {
        if (seq === this._controllerSeq) logPlaybackError(e);
      }
    })();
  }

  private updateMediaSession() {
    // First: MPRIS also needs the "nothing playing" snapshots, which this
    // method returns early on below.
    this.reportMpris();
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

  /**
   * Push the playback snapshot MPRIS needs. Same funnels as the Media Session
   * updates above, so the two stay in lockstep. The Tauri guard lives in the
   * service (`reportPlayback`), which is a one-line no-op in a plain browser.
   */
  private reportMpris() {
    const t = this.currentTrack;
    const seeked = this._mprisSeeked;
    this._mprisSeeked = false;
    // Mirrors QueueManager.next(): repeat-one always advances, the last track
    // only advances when repeat wraps; prev() always lands somewhere.
    const hasNext =
      !!t &&
      (this.qm.repeat === 'one' ||
        this.qm.currentIndex < this.qm.queue.length - 1 ||
        this.qm.repeat === 'all');
    reportPlayback({
      status: !t ? 'stopped' : this.isPlaying ? 'playing' : 'paused',
      title: t?.title,
      artist: t?.artist,
      // Queued tracks carry no album (dropped when the queue is built), so
      // the field is omitted rather than guessed.
      durationMs: t ? Math.round(t.duration * 1000) : undefined,
      positionMs: Math.round(this.currentTime * 1000),
      coverUrl: t?.cover_art ? getCoverArtUrl(auth, t.cover_art, '300') : undefined,
      volume: this.volume,
      shuffle: this.shuffle,
      repeat: this.repeat,
      trackId: t?.id,
      hasNext,
      hasPrevious: !!t,
      seeked,
    });
  }

  /**
   * Apply one desktop MPRIS command. Deliberately thin: every case lands on an
   * existing public method so media keys behave exactly like the UI.
   */
  private applyMediaCommand(command: MediaCommand) {
    switch (command.action) {
      case 'play':
        if (!this.isPlaying) this.audio?.play().catch(logPlaybackError);
        break;
      case 'pause':
        if (this.isPlaying) this.audio?.pause();
        break;
      case 'playPause':
        this.togglePlay();
        break;
      case 'stop':
        // The store has no "stopped but loaded" state: Stop = pause at zero
        // (the next report still says `paused`, which is what we are).
        this.audio?.pause();
        this.seek(0);
        break;
      case 'next':
        this.playNext();
        break;
      case 'previous':
        this.playPrevious();
        break;
      case 'seek':
        if (typeof command.offsetMs === 'number') {
          this.seek(this.currentTime + command.offsetMs / 1000);
        }
        break;
      case 'setPosition':
        if (typeof command.positionMs === 'number') this.seek(command.positionMs / 1000);
        break;
      case 'setVolume':
        if (typeof command.volume === 'number') this.setVolume(command.volume);
        break;
      case 'setShuffle':
        if (typeof command.shuffle === 'boolean' && command.shuffle !== this.shuffle) {
          this.toggleShuffle();
        }
        break;
      case 'setRepeat':
        // Repeat cycles off → all → one → off: two steps reach any value.
        for (let i = 0; i < 2 && command.repeat && this.repeat !== command.repeat; i++) {
          this.toggleRepeat();
        }
        break;
      case 'openUri':
        // Only http(s) survives the Rust boundary, and nothing yet maps a raw
        // URL back onto a queue entry — accepted, then deliberately ignored.
        break;
      default:
        break;
    }
  }

  /**
   * Single funnel for every `setSrc` — the one place a stream URL meets an
   * audio controller.
   *
   * The desktop webview resolves `stream://localhost/…` itself, through
   * Tauri's credential-free protocol. The native audio plugin (mobile) only
   * understands http(s)/file URLs, so on that controller alone we ask Rust to
   * mint a direct URL (`mint_stream_url`: re-parses the credential-free URL,
   * takes the host from `AuthState` — never from the URL — and signs). That
   * mint is the only place a live credential leaves Rust, once per setSrc,
   * on the native path only.
   *
   * Returns false when no source was set (mint failed): the caller must not
   * `play()` over a stale source, and the failure must not reach the
   * controller's error path either — that path retries once and then skips
   * the rest of the queue. The user is told instead.
   */
  private async setAudioSrc(url: string): Promise<boolean> {
    const audio = this.audio;
    if (!audio) return false;
    let target = url;
    if (url.startsWith('stream://') && audio instanceof NativeAudioController) {
      try {
        target = await invoke<string>('mint_stream_url', { streamUrl: url });
      } catch (e) {
        logPlaybackError(e);
        toast.showToast({
          type: 'error',
          title: 'Playback failed',
          message: 'Could not prepare an authenticated stream',
        });
        return false;
      }
    }
    audio.setSrc(target);
    // Ticket 40 — arm the stream-start measurement. The next `onPlay` (this
    // source actually producing audio) is the "first audible sample"; a resume
    // from pause does not arm, because no new source was set.
    if (typeof performance !== 'undefined') this._streamStartAt = performance.now();
    return true;
  }

  /**
   * Consume the armed stream-start timer on the first `onPlay` after a source
   * was set. Idempotent: the timer is cleared the moment it is read.
   */
  private recordStreamStartIfArmed() {
    if (this._streamStartAt === null) return;
    const start = this._streamStartAt;
    this._streamStartAt = null;
    if (typeof performance !== 'undefined') recordStreamStart(performance.now() - start);
  }

  async playTrack(track: TrackRow, queue: TrackRow[] = []) {
    if (!this.audio) return;
    this.cancelCrossfade();

    let url: string;
    try {
      ({ url } = await this.router.resolveSource(track));
    } catch (e) {
      // Never an unhandled rejection; the user must know playback didn't start.
      logPlaybackError(e);
      toast.showToast({
        type: 'error',
        title: 'Playback failed',
        message: `Could not resolve a stream for ${track.title}`,
      });
      return;
    }
    const queuedTracks = (queue.length > 0 ? queue : [track]).map((t) =>
      this.router.toQueuedTrack(t),
    );
    const target = this.router.toQueuedTrack(track);
    target.url = url;
    this.qm.playTrack(target, queuedTracks);
    this.syncState();
    this.beginScrobbleSession(track.id);

    if (!(await this.setAudioSrc(url))) return;
    this.updateMediaSession();
    this.audio?.play().catch(logPlaybackError);
  }

  /**
   * Re-resolve stream URL at play time (never trust a stored URL after
   * server switch / token rotation / restart). Falls back to stored URL
   * only for local file:// sources.
   */
  private async resolvePlayUrl(
    track: QueuedTrack,
    opts: { transcode?: boolean } = {},
  ): Promise<string> {
    if (track.url.startsWith('file://') && opts.transcode !== true) return track.url;
    try {
      const { url } = await this.router.resolveSource(
        {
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
        } as TrackRow,
        opts,
      );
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

  private async retryCurrentPlayback(opts: { transcode?: boolean } = {}) {
    const track = this.currentTrack;
    if (!track || !this.audio) return;
    try {
      const url = await this.resolvePlayUrl(track, opts);
      if (!(await this.setAudioSrc(url))) return; // already toasted
      await this.audio?.play();
    } catch (e) {
      // Back through the classification funnel (ticket 19): fixed per-cause
      // copy, the "Skipped" mark, and the queue advance all live there.
      this.handlePlaybackError(e);
    }
  }

  /**
   * Ticket 19 — classify one playback failure and act on the cause.
   *
   * - `reauth`: stop, fixed copy, hand off to the sign-in flow (never retry).
   * - retryable (`unreachable`/`transient`/`unknown`) and not yet tried:
   *   one automatic re-resolve + restart — the user is told we're retrying.
   * - anything else (and every second failure): fail the current track with
   *   fixed per-cause copy, mark it skipped, and advance the queue.
   *
   * The raw failure is only ever logged through the redaction choke point;
   * toasts carry {@link PLAYBACK_COPY}, never the error's own text.
   */
  private handlePlaybackError(raw: unknown): void {
    logPlaybackError(raw);
    const cause = classifyPlaybackError(raw);
    // Ticket 40 — error rate by cause (bounded counts in `metrics.ts`).
    recordPlaybackError(cause);
    if (cause === 'reauth') {
      this.handleReauthRequired();
      return;
    }
    const track = this.currentTrack;
    if (RETRYABLE[cause] && !this._errorRetried) {
      this._errorRetried = true;
      toast.showToast({
        type: 'error',
        title: 'Playback failed',
        message: track ? `Retrying ${track.title}` : 'Retrying playback',
      });
      void this.retryCurrentPlayback();
      return;
    }
    // A format the engine cannot decode is terminal for the *file*, not for the
    // *track*: the server can almost always transcode it to something we can
    // play. One attempt, from a budget of its own — see `_errorTranscoded`.
    if (cause === 'unsupported' && !this._errorTranscoded && this.canTranscode(track)) {
      this._errorTranscoded = true;
      toast.showToast({
        type: 'info',
        title: 'Unsupported format',
        message: track
          ? `Retrying ${track.title} as a server transcode…`
          : 'Retrying as a server transcode…',
      });
      void this.retryCurrentPlayback({ transcode: true });
      return;
    }
    this._errorRetried = false;
    this.failCurrentTrack(cause);
  }

  /**
   * Whether a server transcode fallback is worth attempting. Only offline rules
   * it out — there is no server to transcode for us, and the local copy is not
   * an alternative (it is the file that just failed to decode).
   */
  private canTranscode(track: QueuedTrack | null): boolean {
    if (!track) return false;
    if (typeof navigator !== 'undefined' && navigator.onLine === false) return false;
    return true;
  }

  /**
   * Unrecoverable: tell the user with fixed copy (naming the track — an
   * unnamed skip reads as the app randomly losing songs), then either hold
   * position (`unreachable`: the queue survives intact and nothing is
   * marked) or mark the track skipped and advance.
   */
  private failCurrentTrack(cause: PlaybackCause): void {
    const copy = PLAYBACK_COPY[cause];
    const track = this.currentTrack;
    if (cause === 'unreachable') {
      this.audio?.pause();
      toast.showToast({ type: 'error', title: 'Playback failed', message: copy, timeout: 8000 });
      return;
    }
    if (track) this.markSkipped(track.id);
    toast.showToast({
      type: 'error',
      title: 'Playback failed',
      message: track ? `${copy} — skipping ${track.title}` : copy,
    });
    this.playNext();
  }

  /**
   * Credentials rejected: stop, say so in fixed copy, and go to the
   * sign-in flow — the app has no in-app re-auth prompt, and retrying a
   * rejected token would loop forever. The dynamic import keeps
   * `$app/navigation` out of this module's static graph.
   */
  private handleReauthRequired(): void {
    this.audio?.pause();
    toast.showToast({
      type: 'error',
      title: 'Sign-in expired',
      message: PLAYBACK_COPY.reauth,
      timeout: 8000,
    });
    void import('$app/navigation')
      .then((m) => m.goto('/login'))
      .catch(() => {});
  }

  /** Ticket 19 — record a give-up so the queue can show it (idempotent). */
  private markSkipped(trackId: string) {
    if (trackId === 'local' || this.skippedTrackIds.includes(trackId)) return;
    this.skippedTrackIds = [...this.skippedTrackIds, trackId];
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

    if (!(await this.setAudioSrc(`file://${filePath}`))) return;
    this.audio?.play().catch(logPlaybackError);
  }

  togglePlay() {
    if (!this.audio) return;
    if (this.isPlaying) {
      this.audio.pause();
    } else {
      this.audio.play().catch(logPlaybackError);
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
    // Ticket 18: a URL resolved by the prefetcher is used as-is — the id +
    // server checks are the invalidation (queue change / server switch miss).
    const url = this.takePrefetch(track) ?? (await this.resolvePlayUrl(track));
    this.syncState();
    if (!(await this.setAudioSrc(url))) return;
    this.audio?.play().catch(logPlaybackError);
  }

  toggleShuffle() {
    this.qm.toggleShuffle();
    this.shuffle = this.qm.shuffle;
    this.queue = this.qm.queue;
    if (this.qm.currentTrack) {
      this.currentTrack = this.qm.currentTrack;
      this.updateGainForCurrent();
    }
    this.reportMpris();
  }

  toggleRepeat() {
    this.qm.toggleRepeat();
    this.repeat = this.qm.repeat;
    this.reportMpris();
  }

  /** Equal-power fade on seek: dip to 0, seek, ramp back. */
  seek(time: number) {
    if (!this.audio) return;
    this.cancelCrossfade();
    // Reported once the seek actually lands (below), so MPRIS `Seeked`
    // carries the new position rather than the old one.
    this._mprisSeeked = true;
    if (!this.audio.supportsVolume) {
      // Fading a controller whose volume does nothing would seek while
      // pretending to duck — just seek.
      this.audio.seek(time);
      this.reportMpris();
      return;
    }
    const target = this.controllerVolume;
    const steps = 6;
    let i = 0;
    const down = () => {
      if (i >= steps) {
        this.audio?.seek(time);
        this.reportMpris();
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
    this.reportMpris();
  }

  /** Recompute ReplayGain factor (call after mode change). */
  refreshReplayGain() {
    this.updateGainForCurrent();
  }

  private updateGainForCurrent() {
    const t = this.currentTrack;
    const mode = getReplayGainMode();
    this._gainFactor = computeGainFactor(mode, t);
    // A controller that applies ReplayGain itself takes the decision in dB — the
    // same tag selection (`selectGain`), told once per track (19f-d-3). It is
    // applied when the engine *opens* a track, so this has to have run before the
    // load: every caller here (syncState, the controller swap, the mode change)
    // does. The queued next track carries its own settings in `queueNext`.
    this.audio?.setReplayGain?.(t ? engineReplayGain(mode, t) : { ...NO_REPLAY_GAIN });
    this.applyVolume();
  }

  /**
   * The volume the *controller* should be at: the user's, times the ReplayGain
   * factor — unless the controller applies ReplayGain itself, in which case
   * folding the factor in here too would apply the track's gain twice (19f-d-3).
   */
  private get controllerVolume(): number {
    const gain = this.audio?.appliesReplayGain ? 1 : this._gainFactor;
    return Math.max(0, Math.min(1, this.volume * gain));
  }

  /** Push user volume × ReplayGain factor to the audio element. */
  private applyVolume() {
    // Honest no-op when the controller can't change volume (native path):
    // never pretend a ramp or a slider drag did something.
    if (!this.audio || !this.audio.supportsVolume) return;
    this.audio.setVolume(this.controllerVolume);
  }

  /**
   * Ticket 18 — resolve the NEXT track ahead of the boundary and warm its
   * bytes into the shared shadow element.
   *
   * Window: the last {@link PREFETCH_LEAD_SEC}s of the current track (tracks
   * shorter than that start at play time; metadata-less players wait — an
   * unknown duration must not trigger an eager prefetch). The resolved URL
   * is cached as `{id, url}`: every use site compares ids, so a queue change
   * invalidates it for free and there is nothing to subscribe to.
   *
   * Warming points `_crossEl` (the same element the crossfade plays through,
   * created lazily) at the URL with `preload = 'auto'`, so a hard cut at the
   * boundary starts from warm HTTP cache instead of a cold request — and the
   * crossfade path gets a ready element for free.
   *
   * On a controller that joins its own tracks (19f-d-3) the same window does the
   * same job by a different route: the next track is handed over with
   * `queueNext`, which fetches and opens it now so the boundary has something to
   * join into. There is no element to warm, and the engine owns the transition.
   */
  private maybePrefetch(time: number) {
    if (this.qm.repeat === 'one') return;
    if (!Number.isFinite(this.duration) || this.duration <= 0) return;
    const next = this.peekNextTrack();
    if (!next || !next.url) return;
    if (this._prefetch?.id === next.id) return; // already warm
    // A hand-off to the engine already failed for this track: its `queueNext`
    // fetches and probes (a real network round trip), so retrying it on every
    // 200 ms tick for the rest of the track would be a request storm. The
    // boundary falls back to the `ended` path either way.
    if (this._queueNextFailedFor === next.id) return;
    const remaining = this.duration - time;
    if (remaining > PREFETCH_LEAD_SEC && this.duration > PREFETCH_LEAD_SEC) return;

    const controller = this.audio;
    void this.resolvePlayUrl(next)
      .then(async (url) => {
        if (!url) return;
        // Queue moved on while resolving — the stale entry is dropped (and
        // the id check below makes it unreachable anyway).
        if (this.peekNextTrack()?.id !== next.id) return;
        this._prefetch = { id: next.id, url, server: this.serverKey() };
        if (controller?.handlesTransitions) {
          const { transition, seconds } = this.plannedTransition();
          try {
            // The queued track's *own* ReplayGain, not the current one's: the
            // engine opens this stream before anything plays it.
            await controller.queueNext?.(
              url,
              transition,
              seconds,
              engineReplayGain(getReplayGainMode(), next),
            );
            this.nextTrackWarmed = true;
          } catch (e) {
            // The engine would not take it (a fetch or a container probe
            // failed). The current track is unaffected, so this is not
            // something the listener must act on: the boundary falls back to
            // the `ended` path, which resolves and loads the track itself — and
            // reports the failure *there*, where it has a visible consequence.
            this._prefetch = null;
            this._queueNextFailedFor = next.id;
            logPlaybackError(e);
          }
          return;
        }
        this.nextTrackWarmed = true;
        this.warmShadow(url);
      })
      .catch(() => {
        // resolvePlayUrl already falls back internally; a failed prefetch
        // only means the boundary pays its own resolve.
      });
  }

  /** Which server the cache entries belong to (mirrors +page's serverKey). */
  private serverKey(): string {
    return `${auth.serverUrl ?? ''}|${auth.username ?? ''}`;
  }

  /**
   * Prefetched URL for `track`, or null — the id check invalidates on queue
   * changes, the server check on a server switch (never serve the old
   * host's URL after a switch).
   */
  private takePrefetch(track: QueuedTrack): string | null {
    const p = this._prefetch;
    if (!p || p.id !== track.id) return null;
    if (p.server !== this.serverKey()) {
      this._prefetch = null;
      this.nextTrackWarmed = false;
      return null;
    }
    return p.url;
  }

  /**
   * Ticket 42 — is the warmed entry still the track after this one?
   *
   * The `nextTrackWarmed` flag only says "a warm entry was written". This
   * re-derives it against the live queue and server identity so a queue edit
   * or a server switch invalidates the readout instead of lying about it.
   * Reads `currentTrack` and the queue, so `$derived` callers re-run when
   * either changes.
   */
  isNextTrackWarmed(): boolean {
    const p = this._prefetch;
    if (!p) return false;
    /*
     * Reactive reads. `QueueManager` is a plain object, so `queue` and
     * `currentTrack` are the only reactive mirrors of playback position in
     * this store. Touching them here is what keeps a `$derived` caller
     * re-evaluating when the queue is swapped or the track advances — the
     * two events that can invalidate a warm entry. Reading only `_prefetch`
     * would leave a stale "warmed" readout on screen after a queue edit.
     */
    const queueNow = this.queue;
    const trackNow = this.currentTrack?.id ?? null;
    if (queueNow.length === 0) return false;
    const next = this.peekNextTrack();
    if (!next || next.id === trackNow) return false;
    return p.id === next.id && p.server === this.serverKey();
  }

  /** Load a URL into the shared shadow element (cache warm + crossfade-ready). */
  private warmShadow(url: string) {
    if (typeof Audio === 'undefined') return;
    if (!this._crossEl) {
      this._crossEl = new Audio();
      this._crossEl.preload = 'auto';
    }
    if (this._crossEl.src !== url) this._crossEl.src = url;
  }

  private maybeStartCrossfade(time: number) {
    if (this._crossfading || !this.isPlaying) return;
    if (this.audio?.handlesTransitions) {
      // The controller runs its own fade — the engine's is started inside its
      // pipeline when the queued next track is `crossfade` seconds away (19f-d-3).
      // Letting this path run as well would layer two fades over one boundary,
      // and only the engine's is measured. The reduced-motion rule is not lost:
      // it is folded into the transition that is handed over in `maybePrefetch`.
      return;
    }
    // A failed attempt is surfaced once (toast); don't loop retries/timeupdate.
    if (this._crossfadeBlocked) return;
    // Ticket 18: a crossfade is motion — honor the OS reduced-motion setting
    // by cutting at the boundary instead of ramping volumes.
    if (prefersReducedMotion()) return;
    if (this.audio && !this.audio.supportsVolume) {
      // Crossfade needs an outgoing volume ramp. On a controller where volume
      // does nothing, a "crossfade" would be a hard cut — skip with a log.
      if (!this._crossfadeUnsupportedLogged) {
        this._crossfadeUnsupportedLogged = true;
        console.info('Crossfade skipped: audio controller does not support volume fades');
      }
      return;
    }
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

  /**
   * How the boundary should sound, in the engine's words (19f-d-3): the
   * listener's crossfade length, or a gapless seam when crossfade is off — and
   * never a crossfade under reduced motion, because a crossfade is motion. That
   * is the same rule `maybeStartCrossfade` applies to the element path, folded
   * into the hand-off instead of a bail-out (the engine never sees a
   * `prefers-reduced-motion`; the caller decides).
   */
  private plannedTransition(): { transition: TransitionName; seconds: number } {
    const seconds = getCrossfadeSeconds();
    if (seconds <= 0 || prefersReducedMotion()) return { transition: 'gapless', seconds: 0 };
    return { transition: 'crossfade', seconds };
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
    // Re-resolve at fade start so a rotated token/server switch never plays
    // a stale URL — unless the prefetcher already resolved it seconds ago
    // (ticket 18): same staleness window as the queue's own stored URLs, and
    // it is exactly the round trip the boundary is supposed to avoid.
    // Start the volume ramp only after src is set (avoids ramping a silent element).
    const cached = this.takePrefetch(next);
    void (cached ? Promise.resolve(cached) : this.resolvePlayUrl(next))
      .then((url) => {
        if (!this._crossfading) return; // cancelled meanwhile — silent by design
        if (!url) {
          this.abortCrossfadeWithNotice('no playable stream URL for the next track');
          return;
        }
        if (outEl.src !== url) outEl.src = url;
        outEl.volume = 0;
        void outEl.play().catch((e) => {
          // Incoming element failed: preserve the outgoing track (abort
          // cancels the ramp and restores its volume) and say so.
          logPlaybackError(e);
          this.abortCrossfadeWithNotice(sanitizeErrorMessage(e, 'the next track would not start'));
        });

        const base = this.controllerVolume;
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
      })
      .catch((e) => {
        // URL resolution died: handle, log redacted, and tell the user —
        // never an unhandled rejection with no visible effect.
        logPlaybackError(e);
        this.abortCrossfadeWithNotice(sanitizeErrorMessage(e, 'stream URL could not be resolved'));
      });
  }

  /**
   * Stop an in-flight crossfade and surface the failure. Cancels the ramp and
   * restores the outgoing track's volume (the current track keeps playing;
   * the normal `ended` → `playNext()` path still advances at track end).
   * Silent when the crossfade was already cancelled by a user action.
   */
  private abortCrossfadeWithNotice(reason: string) {
    const wasCrossfading = this._crossfading;
    this.cancelCrossfade();
    if (!wasCrossfading) return;
    // Block per-track retry spam; re-armed on the next track change.
    this._crossfadeBlocked = true;
    this.crossfadeBlocked = true;
    const kept = this.currentTrack?.title;
    toast.showToast({
      type: 'warning',
      title: 'Crossfade failed',
      message: kept
        ? `Kept playing ${kept} — ${reason}`
        : `Kept playing the current track — ${reason}`,
    });
  }

  private finishCrossfade(next: QueuedTrack, outEl: HTMLAudioElement) {
    const pos = outEl.currentTime;
    const resumeUrl = outEl.currentSrc || outEl.src || next.url;
    this.audio?.pause();
    requestAnimationFrame(() => {
      // A user-initiated track change owns the element now — never seek or
      // play over it.
      if (this.currentTrack?.id !== next.id) return;
      // Resume through the setSrc funnel (only the native path ever mints,
      // and crossfade is desktop-only — but there is still one funnel). The
      // promise is ignored on purpose: failure already toasts inside.
      void this.setAudioSrc(resumeUrl).then((ok) => {
        if (!ok) return; // already told the user; never seek over unset src
        this.audio?.seek(pos);
        this.applyVolume();
        this.audio?.play().catch((e) => {
          // Handoff failure would otherwise stop playback dead and silently:
          // tell the user, then re-resolve + restart through the retry path.
          logPlaybackError(e);
          toast.showToast({
            type: 'error',
            title: 'Playback failed',
            message: `Could not continue ${next.title} — retrying`,
          });
          void this.retryCurrentPlayback();
        });
      });
    });
    outEl.pause();
    outEl.removeAttribute('src');
    this._crossfading = false;
    this._crossRaf = 0;

    this.qm.next();
    this.syncState();
    this.beginScrobbleSession(next.id);
    this.updateMediaSession();
  }

  /**
   * A track change the controller did not load — the engine's gapless seam, or
   * the end of its crossfade (19f-d-3). The audio is already playing the next
   * track, so this is the *advance without the load*: finish the accounts for the
   * track that just ended, move the queue pointer, and re-arm the boundary.
   *
   * `generation` is only carried for the log line; the change itself is the event.
   */
  private handleTrackChange(generation: number) {
    // `currentTime` is still the finished track's last known position: the
    // controller emits this before it overwrites the position with the new
    // track's first progress tick.
    this.maybeRecordPlay(this.currentTime);
    // What we handed the engine for this boundary. If it is not the track the
    // queue now points at, the queue was edited mid-fade and the audible track
    // is one the listener no longer asked for — which would otherwise be
    // *scrobbled under the wrong id* below, not merely mislabelled.
    const handed = this._prefetch?.id ?? null;
    const next = this.qm.next();
    if (next && (handed === null || next.id === handed)) {
      this.syncState();
      this.beginScrobbleSession(next.id);
      this.updateMediaSession();
      this.reportMpris();
      return;
    }
    console.info(
      `Track change from the audio engine did not match the queue (generation ${generation})`,
    );
    if (!next) {
      // Nothing follows, so there is no state in which "playing a track that is
      // not in the queue" renders correctly. Stop, and let the next command
      // decide what plays.
      this.audio?.pause();
      this.isPlaying = false;
      this.updateMediaSession();
      return;
    }
    // The queue's own next is what the listener asked for, so hand it to the
    // engine properly. A load abandons the fade in progress, which is a cut —
    // and a cut is the right sound for "the track fading in is not what I chose".
    void this.playAtCurrent(next);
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
    if (this.audio && this.audio.supportsPlaybackRate) {
      this.audio.setPlaybackRate(valid);
    }
    // The preference is stored regardless; the UI disables the control (with
    // an explanation) when the active controller can't apply it.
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
    let url: string;
    try {
      ({ url } = await this.router.resolveSource(track));
    } catch (e) {
      logPlaybackError(e);
      toast.showToast({
        type: 'error',
        title: 'Could not add to queue',
        message: `Could not resolve a stream for ${track.title}`,
      });
      return;
    }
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
    this._errorTranscoded = false;
    this._stalledToastShown = false;
    // New track context: a previously failed crossfade may be retried.
    this._crossfadeBlocked = false;
    this.crossfadeBlocked = false;
    // …and a failed hand-off to the engine may be attempted for a new next track.
    this._queueNextFailedFor = null;
    // The warm entry belonged to the track that just started — it is now
    // the *current* track, not the next one. Re-warm on the next lead window.
    this.nextTrackWarmed = false;
    // New track context: the local play (ticket 17) may be recorded again.
    this._playRecorded = false;
    if (trackId === 'local') {
      this._scrobbleTrackId = null;
      return;
    }
    // Playing it again means it is no longer "Skipped" (ticket 19).
    if (this.skippedTrackIds.includes(trackId)) {
      this.skippedTrackIds = this.skippedTrackIds.filter((id) => id !== trackId);
    }
    this._scrobbleTrackId = trackId;
    this._scrobbleStartTimeMs = Date.now();
    this._scrobbleDone = false;
    void notifyNowPlaying(trackId);
  }

  private maybeScrobble(positionSec: number) {
    this.maybeRecordPlay(positionSec);
    if (!this._scrobbleTrackId || this._scrobbleDone) return;
    if (isScrobbleEligible(this.duration, positionSec)) {
      this._scrobbleDone = true;
      void submitScrobble(this._scrobbleTrackId, this._scrobbleStartTimeMs);
    }
  }

  /**
   * Ticket 17 — record one local play the first time the eligibility
   * threshold crosses this session. Riding `timeupdate` covers natural ends,
   * pause-at-the-end and seek-past alike; `onEnded` calls this as a safety
   * net. The same threshold scrobbling uses (`isScrobbleEligible`), and
   * deliberately not gated on the last.fm opt-out — see `recordLocalPlay`.
   */
  private maybeRecordPlay(positionSec: number) {
    const id = this._scrobbleTrackId;
    if (!id || this._playRecorded) return;
    if (!isScrobbleEligible(this.duration, positionSec)) return;
    this._playRecorded = true;
    void recordLocalPlay(id, this.duration, positionSec);
  }

  private syncState() {
    this.queue = this.qm.queue;
    // The queue is the only source of truth for what plays next, and a controller
    // that joins its own tracks holds a *copy* of that decision (19f-d-3): a
    // removal, a shuffle or a repeat change can each make its queued track the
    // wrong song, and nothing would notice until the boundary played it. Forget
    // the copy here — this runs exactly when the queue state is re-read — and the
    // next lead window queues the right one. (A `load` already clears it inside
    // the engine; this is for edits that do not reload.) `_prefetch` is
    // deliberately left alone: `playAtCurrent` reads it right after this call.
    const cleared = this.audio?.clearNext?.();
    if (cleared) void cleared.catch(logPlaybackError);
    if (this.qm.currentTrack) {
      this.currentTrack = this.qm.currentTrack;
      this.updateGainForCurrent();
    }
  }

  private async persistQueue() {
    try {
      // Never persist stream URLs — resolvePlayUrl re-derives them at play
      // time (server switch / token rotation), and the non-Tauri fallback
      // still embeds Subsonic auth query params (u/t/s).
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
      console.error('Failed to persist queue:', sanitizeErrorMessage(e));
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
      console.error('Failed to restore queue:', sanitizeErrorMessage(e));
    }
  }

  destroy() {
    this._mediaSessionCleanup?.();
    this._mediaSessionCleanup = null;
    this._mprisCleanup?.();
    this._mprisCleanup = null;
    if (this._mprisTimer !== null) {
      clearInterval(this._mprisTimer);
      this._mprisTimer = null;
    }
    if (this._onVisibilityChange && typeof document !== 'undefined') {
      document.removeEventListener('visibilitychange', this._onVisibilityChange);
      this._onVisibilityChange = null;
    }
    if (this._onBeforeUnload && typeof window !== 'undefined') {
      window.removeEventListener('beforeunload', this._onBeforeUnload);
      this._onBeforeUnload = null;
    }
    this.audio?.pause();
    for (const off of this._audioCleanup) off();
    this._audioCleanup = [];
  }
}

export const player = new PlayerStore();
