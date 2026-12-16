import type { AdoptedQueue, PersistedQueue, ServerQueue, TrackRow } from '../services/types';
import { QueueClient } from './queue_client';
import type { QueuedTrack, RepeatMode } from '../services/queue';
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
  loadServerPlayQueue,
  saveServerPlayQueue,
  adoptQueueState,
  getAllAlbums,
  getTracksByAlbum,
} from '../services/queries';
import { getSimilarSongs } from '../services/discovery';
import {
  getRestoreQueueOnStartup,
  getVolume,
  setVolumePreference,
  getPlaybackSpeed,
  setPlaybackSpeedPreference,
  VALID_SPEEDS,
  resolveEffectiveMaxBitRate,
  getTranscodeFormat,
  getCrossfadeSeconds,
  getReplayGainMode,
  getAutoplayEnabled,
  setAutoplayEnabled,
  getSavedPlaybackPosition,
  setSavedPlaybackPosition,
  clearSavedPlaybackPosition,
  getBufferProfilePreference,
  setBufferProfilePreference,
  type BufferProfileMode,
} from '../services/prefs';
import {
  NO_REPLAY_GAIN,
  replayGainDecision,
  toEngineReplayGain,
  type EngineReplayGain,
} from '../services/replaygain';
import {
  isScrobbleEligible,
  notifyNowPlaying,
  submitScrobble,
  flushScrobbles,
} from '../services/scrobble';
import { recordLocalPlay } from '../services/play_stats';
import {
  liveSourceToFormat,
  type BufferTelemetryInput,
  type LiveSourceInfo,
  type ParsedTrackAudio,
} from '../services/audioQuality';
import {
  classifyPlaybackFailure,
  isOffline,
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
import { SvelteMap, SvelteSet } from 'svelte/reactivity';
import {
  clearAndroidMediaSession,
  installMediaSession,
  onAndroidMediaCommand,
  setMediaSessionMetadata,
  setMediaSessionPlaybackState,
  syncAndroidMediaSession,
} from '../services/media_session';
import { onMediaCommand, reportPlayback, type MediaCommand } from '../services/mpris';
import { isAndroidRuntime } from '../navigation/platform';
import { acoustic } from './acoustic.svelte';
import { assertNever } from '../types/exhaustive';
import {
  classifyJukeboxError,
  formatOutputServerLabel,
  jukeboxControl,
  jukeboxEntriesToQueuedTracks,
  mergeJukeboxStatus,
  type JukeboxCommand,
  type JukeboxStatus,
  type OutputTarget,
} from '../services/jukebox';

export type { RepeatMode, QueuedTrack } from '../services/queue';
export type { OutputTarget, JukeboxStatus } from '../services/jukebox';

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
  /**
   * The queue's handle. The rules live in the core; this is the client that
   * asks the shell for them (ADR-0011).
   */
  queue?: QueueClient;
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
    const max = resolveEffectiveMaxBitRate();
    const format = getTranscodeFormat();
    url.searchParams.delete('format');
    url.searchParams.delete('maxBitRate');
    if (transcode) {
      url.searchParams.set('format', format);
      url.searchParams.set('maxBitRate', String(TRANSCODE_FALLBACK_BITRATE));
    } else if (max > 0) {
      url.searchParams.set('maxBitRate', String(max));
      url.searchParams.set('format', format);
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
  const isWebShim = () =>
    typeof window !== 'undefined' && '__RESONANCE_WEB_SHIM__' in window;

  const remoteStreamUrl = (trackId: string, transcode = false): string => {
    if (!authStore.serverUrl || !authStore.username || !authStore.token || !authStore.salt)
      return '';
    if (isWebShim()) {
      const win = window as unknown as {
        __RESONANCE_DEMO_HOST__?: string;
        __RESONANCE_DEMO_STREAM_URL__?: (id: string) => string;
      };
      const isDemo =
        authStore.serverUrl === win.__RESONANCE_DEMO_HOST__ ||
        /^https?:\/\/(localhost|127\.0\.0\.1)(:|\/|$)/i.test(authStore.serverUrl);
      if (isDemo && win.__RESONANCE_DEMO_STREAM_URL__) {
        return win.__RESONANCE_DEMO_STREAM_URL__(trackId);
      }
    }
    if (isTauri()) {
      return buildStreamUrl(
        trackId,
        resolveEffectiveMaxBitRate(),
        transcode,
        getTranscodeFormat(),
      );
    }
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
      if (!transcode && !isWebShim()) {
        const localPath = downloadStore.getFilePath(track.id);
        if (localPath) return { url: `file://${localPath}`, isLocal: true };
      }
      return { url: remoteStreamUrl(track.id, transcode), isLocal: false };
    },
    toQueuedTrack: (track: TrackRow): QueuedTrack => {
      return {
        id: track.id,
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
  /** Non-persisted sleep wind-down multiplier (1 -> 0 over final 15s). */
  sleepGainMultiplier: number = $state(1);
  currentIndex: number | null = $state(null);
  controllerKind: 'engine' | 'native' | 'html' = $state('html');
  /** What the native engine last decoded. `null` on the HTML/native paths. */
  liveSource: LiveSourceInfo | null = $state(null);
  bufferHealth: BufferTelemetryInput | null = $state(null);
  bufferProfile: BufferProfileMode = $state(getBufferProfilePreference());
  currentIsLocal: boolean = $state(false);
  autoplayEnabled: boolean = $state(getAutoplayEnabled());
  hasResumablePosition: boolean = $state(false);
  outputTarget: OutputTarget = $state({
    kind: 'local',
    controllerKind: 'html',
    deviceName: null,
  });

  get isJukeboxActive(): boolean {
    return this.outputTarget.kind === 'jukebox';
  }

  get jukeboxStatus(): JukeboxStatus | null {
    return this.outputTarget.kind === 'jukebox' ? this.outputTarget.status : null;
  }

  private _pendingResumePosition: number | null = null;
  private _seekAfterLoad: number | null = null;
  private _lastSavedPosAt = 0;
  /** Last publish of the queue to the server, so it is not sent per tick. */
  private _lastServerQueueSaveAt = 0;
  private _autoplayInFlight = false;

  private _trackMeta = new SvelteMap<
    string,
    {
      album: string | null;
      album_id: string | null;
      artist_id: string | null;
      bit_rate: number | null;
      path: string | null;
      genre: string | null;
      bit_depth: number | null;
      sampling_rate: number | null;
      channel_count: number | null;
      suffix: string | null;
    }
  >();
  private _localTrackIds = new SvelteSet<string>();

  private audio: AudioController | null = null;
  private _eqUnsub: (() => void) | null = null;
  /** Unsubscribers for the listeners on the currently bound controller. */
  private _audioCleanup: Array<() => void> = [];
  /** Monotonic id so a superseded controller swap can't finish its restore. */
  private _controllerSeq = 0;
  private readonly qm: QueueClient;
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
  /**
   * The resolved play URL per track id, with the server it was minted for.
   *
   * The queue carries no URL — a queue that carried one would carry a
   * credential with it — so the webview keeps the resolved URL beside the
   * queue, keyed by the track it belongs to. The server is part of the key:
   * a URL minted for one server is not valid for another.
   */
  private _urls = new SvelteMap<string, { url: string; server: string }>();
  /**
   * The ReplayGain the core decided, by track id and mode.
   *
   * The **promise**, not the answer: two callers asking at once must wait
   * for the same question, or the gain could be applied after the track it
   * belongs to has already been opened.
   */
  private _gainDecisions = new SvelteMap<
    string,
    Promise<{ settings: EngineReplayGain; factor: number }>
  >();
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
  private _androidMediaCleanup: (() => void) | null = null;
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
  private _jukeboxPollTimer: ReturnType<typeof setInterval> | null = null;
  private _jukeboxPollInFlight = false;

  constructor(deps: PlayerDependencies = {}) {
    this.qm = deps.queue ?? new QueueClient();
    this.router = deps.playbackRouter ?? createDefaultRouter(auth, downloads);

    const doPersist = () => this.persistQueue();
    this._debouncedPersist = debounce(doPersist, 300);
    this._flushPersist = () => {
      doPersist();
    };
  }

  init(controller: AudioController) {
    this.bindController(controller);
    this._eqUnsub?.();
    this._eqUnsub = acoustic.subscribe((bands, preampDb) => this.setEqProfile(bands, preampDb));

    this.qm.onChange(() => this._debouncedPersist());

    this._onVisibilityChange = () => {
      if (document.visibilityState === 'hidden') {
        this._flushPersist();
        this.persistPositionNow();
        void flushScrobbles();
      }
    };
    this._onBeforeUnload = () => {
      this._flushPersist();
      this.persistPositionNow();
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

    void this.updateGainForCurrent();

    // The shell holds the live queue (ADR-0011), so the webview takes its
    // state first — and then, if the preference says so, replaces it with
    // the persisted one.
    const queueLoaded = this.qm.load().catch(() => undefined);
    if (getRestoreQueueOnStartup()) {
      void queueLoaded.then(async () => {
        // Ticket 40 — queue restore latency: startup call site only, measured
        // to the moment `restoreQueue` settles (it never rejects).
        const restoreStartedAt = performance.now();
        await this.restoreQueue();
        recordQueueRestore(performance.now() - restoreStartedAt);
      });
    }

    this._mediaSessionCleanup = installMediaSession({
      play: () => {
        if (this.outputTarget.kind === 'jukebox') {
          if (!this.isPlaying) {
            void this.togglePlay();
          }
          return;
        }
        return this.audio?.play().catch(() => {});
      },
      pause: () => {
        if (this.outputTarget.kind === 'jukebox') {
          if (this.isPlaying) {
            void this.togglePlay();
          }
          return;
        }
        return this.audio?.pause();
      },
      nextTrack: () => this.playNext(),
      previousTrack: () => this.playPrevious(),
      seekTo: (seconds: number) => this.seek(seconds),
    });

    // MPRIS: media keys / playerctl flow back in as typed commands, and the
    // ~1s tick keeps the D-Bus `Position` property moving while playing.
    this._mprisCleanup = onMediaCommand((command) => {
      void this.applyMediaCommand(command);
    });
    this._androidMediaCleanup = onAndroidMediaCommand((command) => {
      void this.applyMediaCommand(command);
    });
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
    this.controllerKind =
      controller instanceof NativeAudioController
        ? 'native'
        : controller.handlesTransitions
          ? 'engine'
          : 'html';
    if (this.outputTarget.kind === 'local') {
      this.outputTarget = {
        kind: 'local',
        controllerKind: this.controllerKind,
        deviceName: controller.deviceInfo?.name ?? this.outputTarget.deviceName,
      };
    }
    const on = (off: () => void) => this._audioCleanup.push(off);
    this.liveSource = null;
    on(
      controller.onTimeUpdate((t) => {
        if (this._pendingResumePosition !== null && t < 0.25 && !this.isPlaying) return;
        this.currentTime = t;
        this.maybeScrobble(t);
        this.maybePrefetch(t);
        this.maybeStartCrossfade(t);
        if (this.isPlaying && t > 1 && Date.now() - this._lastSavedPosAt >= 3000) {
          this.persistPositionNow();
          if (Date.now() - this._lastServerQueueSaveAt >= 15_000) {
            void this.persistServerQueue();
          }
        }
      }),
    );
    on(
      controller.onLoadedMetadata((d) => {
        this.duration = d;
        if (this._seekAfterLoad !== null && Number.isFinite(d) && d > 0) {
          const target = Math.min(this._seekAfterLoad, Math.max(0, d - 1));
          this._seekAfterLoad = null;
          controller.seek(target);
          this.currentTime = target;
        }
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
        this.persistPositionNow();
        void this.persistServerQueue();
        setMediaSessionPlaybackState('paused');
        this.reportMpris();
      }),
    );
    on(
      controller.onEnded(() => {
        // Safety net: a track that reached its end without a crossing
        // timeupdate still records its play (ticket 17).
        this.maybeRecordPlay(this.currentTime);
        clearSavedPlaybackPosition(this.serverKey());
        this.hasResumablePosition = false;
        void this.playNext();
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
    const offTrackChange = controller.onTrackChange?.((generation) => {
      void this.handleTrackChange(generation);
    });
    if (offTrackChange) on(offTrackChange);
    const offDeviceChange = controller.onDeviceChange?.((device) => {
      acoustic.applyEngineDevice(device);
      if (this.outputTarget.kind === 'local') {
        this.outputTarget = {
          ...this.outputTarget,
          deviceName: device?.name ?? null,
        };
      }
    });
    if (offDeviceChange) on(offDeviceChange);
    const off = controller.onTrackFormat?.((info) => {
      this.liveSource = {
        codec: info.codec,
        bitsPerSample: info.bitsPerSample,
        sampleRate: info.sampleRate,
        channels: info.channels,
        channelTransform: info.channelTransform ?? null,
      };
    });
    if (off) on(off);
    this.bufferHealth = null;
    const offBuffer = controller.onBufferTelemetry?.((status) => {
      this.bufferHealth = {
        bufferProfile: status.bufferProfile ?? this.bufferProfile,
        bufferTargetMs: status.bufferTargetMs,
        ringCapacityFrames: status.ringCapacityFrames,
        ringAvailableFrames: status.ringAvailableFrames,
        ringOccupancyPct: status.ringOccupancyPct,
        underruns: status.underruns,
        streamErrors: status.streamErrors,
      };
    });
    if (offBuffer) on(offBuffer);
    if (this.controllerKind === 'engine') {
      if (controller.deviceInfo) {
        acoustic.applyEngineDevice(controller.deviceInfo);
      } else {
        void acoustic.refreshDeviceInfo();
      }
    }
    controller.setPreampGain?.(acoustic.effectivePreampDb);
    controller.setEqBands?.([...acoustic.bands]);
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
    void this.updateGainForCurrent();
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
    // Mirrors the core's `next_track()`: repeat-one always advances, the last
    // track only advances when repeat wraps; the previous track always lands
    // somewhere.
    const hasNext =
      !!t &&
      (this.qm.repeat === 'one' ||
        (this.qm.currentIndex ?? -1) < this.qm.queue.length - 1 ||
        this.qm.repeat === 'all');
    const snapshot = {
      status: (!t ? 'stopped' : this.isPlaying ? 'playing' : 'paused') as
        | 'playing'
        | 'paused'
        | 'stopped',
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
    };
    reportPlayback(snapshot);

    if (isAndroidRuntime()) {
      if (!t) {
        clearAndroidMediaSession();
      } else {
        const meta = this.getTrackMeta(t.id);
        syncAndroidMediaSession({
          status: snapshot.status,
          trackId: t.id,
          title: t.title,
          artist: t.artist,
          album: meta?.album ?? '',
          coverUri: snapshot.coverUrl ?? null,
          durationMs: snapshot.durationMs ?? 0,
          positionMs: snapshot.positionMs,
          hasNext,
          hasPrevious: !!t,
          shuffle: this.shuffle,
          repeat: this.repeat,
        });
      }
    }
  }

  /**
   * Apply one desktop MPRIS command. Deliberately thin: every case lands on an
   * existing public method so media keys behave exactly like the UI.
   */
  private async applyMediaCommand(command: MediaCommand) {
    switch (command.action) {
      case 'play':
        if (!this.isPlaying) {
          if (this.outputTarget.kind === 'jukebox') {
            await this.runJukeboxCommand({ action: 'start' });
          } else {
            this.audio?.play().catch(logPlaybackError);
          }
        }
        break;
      case 'pause':
        if (this.isPlaying) {
          if (this.outputTarget.kind === 'jukebox') {
            await this.runJukeboxCommand({ action: 'stop' });
          } else {
            this.audio?.pause();
          }
        }
        break;
      case 'playPause':
        this.togglePlay();
        break;
      case 'stop':
        // The store has no "stopped but loaded" state: Stop = pause at zero
        // (the next report still says `paused`, which is what we are).
        if (this.outputTarget.kind === 'jukebox') {
          await this.runJukeboxCommand({ action: 'stop' });
        } else {
          this.audio?.pause();
        }
        this.seek(0);
        break;
      case 'next':
        await this.playNext();
        break;
      case 'previous':
        await this.playPrevious();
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
          await this.toggleShuffle();
        }
        break;
      case 'setRepeat':
        // Repeat cycles off → all → one → off: two steps reach any value.
        // Each step is awaited, because the queue answers over a round trip
        // and the loop reads the value it is stepping towards.
        for (let i = 0; i < 2 && command.repeat && this.repeat !== command.repeat; i++) {
          await this.toggleRepeat();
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

  async switchToJukebox(): Promise<boolean> {
    if (this.outputTarget.kind === 'jukebox') return true;
    if (!auth.serverUrl) {
      toast.showToast({
        type: 'error',
        title: 'Server Jukebox unavailable',
        message: 'Sign in to a server to control its Jukebox output.',
      });
      return false;
    }

    try {
      let status = await jukeboxControl({ action: 'get' });
      this.audio?.pause();
      this.cancelCrossfade();

      if (status.entries.length === 0 && this.qm.queue.length > 0) {
        const songIds = this.qm.queue.filter((t) => t.id !== 'local').map((t) => t.id);
        if (songIds.length > 0) {
          await jukeboxControl({ action: 'set', songIds });
          const targetIdx = this.qm.currentIndex ?? 0;
          if (targetIdx > 0 && targetIdx < songIds.length) {
            await jukeboxControl({ action: 'skip', index: targetIdx, offset: 0 });
          }
          status = await jukeboxControl({ action: 'get' });
        }
      }

      this.outputTarget = {
        kind: 'jukebox',
        serverName: formatOutputServerLabel(auth.serverUrl),
        status,
        lastError: null,
        syncing: false,
      };
      this.applyJukeboxStatus(status);
      this.startJukeboxPolling();
      return true;
    } catch (err) {
      const classified = classifyJukeboxError(err);
      toast.showToast({
        type: 'error',
        title: 'Server Jukebox unavailable',
        message: sanitizeErrorMessage(classified.message),
      });
      return false;
    }
  }

  switchToLocal(options: { stopServer?: boolean } = {}): void {
    this.stopJukeboxPolling();
    if (this.outputTarget.kind === 'jukebox' && options.stopServer) {
      void jukeboxControl({ action: 'stop' }).catch(() => {});
    }
    this.outputTarget = {
      kind: 'local',
      controllerKind: this.controllerKind,
      deviceName: acoustic.deviceInfo?.name ?? this.audio?.deviceInfo?.name ?? null,
    };
    this.supportsVolume = this.audio?.supportsVolume ?? true;
    this.supportsPlaybackRate = this.audio?.supportsPlaybackRate ?? true;
    this.queue = this.qm.queue;
    this.currentIndex = this.qm.currentIndex;
    this.currentTrack = this.qm.currentTrack;
    this.duration = this.qm.currentTrack?.duration ?? 0;
    this.currentTime = 0;
    this.isPlaying = false;
    this.volume = getVolume();
    this.applyVolume();
    this.updateMediaSession();
  }

  async refreshJukebox(): Promise<void> {
    if (this.outputTarget.kind !== 'jukebox') return;
    await this.runJukeboxCommand({ action: 'get' });
  }

  async syncLocalQueueToJukebox(): Promise<void> {
    if (this.outputTarget.kind !== 'jukebox') return;
    const songIds = this.qm.queue.filter((t) => t.id !== 'local').map((t) => t.id);
    if (songIds.length === 0) return;
    await jukeboxControl({ action: 'set', songIds });
    const targetIdx = this.qm.currentIndex ?? 0;
    if (targetIdx > 0 && targetIdx < songIds.length) {
      await jukeboxControl({ action: 'skip', index: targetIdx, offset: 0 });
    }
    await this.runJukeboxCommand({ action: 'get' });
  }

  async shuffleJukebox(): Promise<void> {
    if (this.outputTarget.kind !== 'jukebox') return;
    await this.runJukeboxCommand({ action: 'shuffle' }, { refreshPlaylist: true });
  }

  async clearJukebox(): Promise<void> {
    if (this.outputTarget.kind !== 'jukebox') return;
    await this.runJukeboxCommand({ action: 'clear' }, { refreshPlaylist: true });
  }

  private startJukeboxPolling(): void {
    this.stopJukeboxPolling();
    if (typeof setInterval === 'undefined') return;
    this._jukeboxPollTimer = setInterval(() => {
      void this.pollJukebox();
    }, 2000);
  }

  private stopJukeboxPolling(): void {
    if (this._jukeboxPollTimer !== null) {
      clearInterval(this._jukeboxPollTimer);
      this._jukeboxPollTimer = null;
    }
    this._jukeboxPollInFlight = false;
  }

  private async pollJukebox(): Promise<void> {
    if (this.outputTarget.kind !== 'jukebox' || this._jukeboxPollInFlight) return;
    this._jukeboxPollInFlight = true;
    try {
      const prev = this.outputTarget.status;
      let status = await jukeboxControl({ action: 'status' });
      const indexChanged = prev?.currentIndex !== status.currentIndex;
      const missingEntries =
        status.currentIndex !== null && (!prev || prev.entries.length === 0);
      if (indexChanged || missingEntries) {
        status = await jukeboxControl({ action: 'get' });
      }
      this.applyJukeboxStatus(status);
    } catch (err) {
      if (this.outputTarget.kind === 'jukebox') {
        const classified = classifyJukeboxError(err);
        this.outputTarget = {
          ...this.outputTarget,
          lastError: classified.message,
          syncing: false,
        };
      }
    } finally {
      this._jukeboxPollInFlight = false;
    }
  }

  private async runJukeboxCommand(
    command: JukeboxCommand,
    opts: { refreshPlaylist?: boolean } = {},
  ): Promise<JukeboxStatus | null> {
    if (this.outputTarget.kind === 'jukebox') {
      this.outputTarget = { ...this.outputTarget, syncing: true };
    }
    try {
      let status = await jukeboxControl(command);
      if (opts.refreshPlaylist && !status.hasEntries) {
        status = await jukeboxControl({ action: 'get' });
      }
      this.applyJukeboxStatus(status);
      return status;
    } catch (err) {
      const classified = classifyJukeboxError(err);
      if (this.outputTarget.kind === 'jukebox') {
        this.outputTarget = {
          ...this.outputTarget,
          syncing: false,
          lastError: classified.message,
        };
      }
      toast.showToast({
        type: 'error',
        title: 'Server Jukebox error',
        message: sanitizeErrorMessage(classified.message),
      });
      return null;
    }
  }

  private applyJukeboxStatus(raw: JukeboxStatus): void {
    if (this.outputTarget.kind !== 'jukebox') return;
    const merged = mergeJukeboxStatus(this.outputTarget.status, raw);
    this.outputTarget = {
      ...this.outputTarget,
      status: merged,
      lastError: null,
      syncing: false,
    };

    for (const entry of merged.entries) {
      this._trackMeta.set(entry.id, {
        album: entry.album || null,
        album_id: this._trackMeta.get(entry.id)?.album_id ?? null,
        artist_id: this._trackMeta.get(entry.id)?.artist_id ?? null,
        bit_rate: entry.bit_rate ?? null,
        path: this._trackMeta.get(entry.id)?.path ?? null,
        genre: this._trackMeta.get(entry.id)?.genre ?? null,
        bit_depth: entry.bit_depth ?? null,
        sampling_rate: entry.sampling_rate ?? null,
        channel_count: entry.channel_count ?? null,
        suffix: entry.suffix ?? null,
      });
    }

    this.isPlaying = merged.playing;
    this.volume = merged.gain;
    this.supportsVolume = true;
    this.supportsPlaybackRate = false;
    if (merged.positionSecs !== null) {
      this.currentTime = merged.positionSecs;
    }
    const projected = jukeboxEntriesToQueuedTracks(merged.entries);
    this.queue = projected;
    const idx =
      merged.currentIndex !== null &&
      merged.currentIndex >= 0 &&
      merged.currentIndex < projected.length
        ? merged.currentIndex
        : projected.length > 0
          ? 0
          : null;
    this.currentIndex = idx;
    const active = idx !== null ? (projected[idx] ?? null) : null;
    this.currentTrack = active;
    this.duration = active?.duration ?? 0;
    this.currentIsLocal = false;
    this.updateMediaSession();
  }

  async playTrack(track: TrackRow, queue: TrackRow[] = []) {
    switch (this.outputTarget.kind) {
      case 'jukebox': {
        const sourceList = queue.length > 0 ? queue : [track];
        this.captureTrackMeta(sourceList);
        const songIds = sourceList.map((t) => t.id);
        const startIdx = Math.max(0, songIds.indexOf(track.id));
        await this.runJukeboxCommand({ action: 'set', songIds });
        if (startIdx > 0) {
          await this.runJukeboxCommand({ action: 'skip', index: startIdx, offset: 0 });
        }
        await this.runJukeboxCommand({ action: 'start' }, { refreshPlaylist: true });
        return;
      }
      case 'local':
        break;
      default:
        return assertNever(this.outputTarget);
    }
    if (!this.audio) return;
    this.cancelCrossfade();
    this._pendingResumePosition = null;
    this._seekAfterLoad = null;
    this.hasResumablePosition = false;
    clearSavedPlaybackPosition(this.serverKey());

    let url: string;
    let isLocal: boolean;
    try {
      ({ url, isLocal } = await this.router.resolveSource(track));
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
    const sourceList = queue.length > 0 ? queue : [track];
    this.captureTrackMeta(sourceList);
    if (isLocal) this._localTrackIds.add(track.id);
    else this._localTrackIds.delete(track.id);
    this.currentIsLocal = isLocal;
    const queuedTracks = sourceList.map((t) => this.router.toQueuedTrack(t));
    const target = this.router.toQueuedTrack(track);
    this.rememberUrl(target.id, url);
    this.rememberUrls(queuedTracks);
    await this.qm.playTrack(target, queuedTracks);
    this.syncState();
    this.beginScrobbleSession(track.id);
    // The gain, before the load: the engine applies it when it opens the
    // track, and the core is the one that decides it.
    await this.updateGainForCurrent();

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
    const stored = this.urlFor(track.id);
    if (stored.startsWith('file://') && opts.transcode !== true) return stored;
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
        this.rememberUrl(track.id, url);
        return url;
      }
    } catch {
      // fall through to stored URL
    }
    return stored;
  }

  async playQueuedTrack(track: QueuedTrack, queue: QueuedTrack[] = []) {
    if (!this.audio) return;
    this._pendingResumePosition = null;
    this._seekAfterLoad = null;
    this.hasResumablePosition = false;
    clearSavedPlaybackPosition(this.serverKey());
    const playing = queue.length > 0 ? queue : [track];
    this.rememberUrls(playing);
    await this.qm.playTrack(track, playing);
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
   * toasts carry the core's fixed copy for the cause, never the error's own
   * text — a server string must never reach a user-facing surface.
   */
  private async handlePlaybackError(raw: unknown): Promise<void> {
    logPlaybackError(raw);
    // **The decision is the core's**: which cause the failure is, what to do
    // about it, and the fixed copy the listener is told. The webview applies
    // it — the toast, the retry, the skip — but it does not decide.
    const decision = await classifyPlaybackFailure(
      raw,
      isOffline(),
      this._errorRetried,
      this._errorTranscoded,
    );
    const cause = decision.cause;
    // Ticket 40 — error rate by cause (bounded counts in `metrics.ts`).
    recordPlaybackError(cause);
    if (cause === 'reauth') {
      this.handleReauthRequired(decision.copy);
      return;
    }
    const track = this.currentTrack;
    if (decision.action === 'retry') {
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
    if (decision.action === 'retry_as_transcode') {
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
    this.failCurrentTrack(cause, decision.copy);
  }

  /**
   * Unrecoverable: tell the user with fixed copy (naming the track — an
   * unnamed skip reads as the app randomly losing songs), then either hold
   * position (`unreachable`: the queue survives intact and nothing is
   * marked) or mark the track skipped and advance.
   */
  private failCurrentTrack(cause: PlaybackCause, copy: string): void {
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
  private handleReauthRequired(copy: string): void {
    this.audio?.pause();
    toast.showToast({
      type: 'error',
      title: 'Sign-in expired',
      message: copy,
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
      title,
      artist,
      duration: 0,
      cover_art: null,
      starred: null,
    };
    this.rememberUrl(queuedTrack.id, `file://${filePath}`);

    await this.qm.playTrack(queuedTrack, [queuedTrack]);
    this.syncState();
    this.updateMediaSession();

    if (!(await this.setAudioSrc(`file://${filePath}`))) return;
    this.audio?.play().catch(logPlaybackError);
  }

  toggleAutoplay() {
    this.autoplayEnabled = !this.autoplayEnabled;
    setAutoplayEnabled(this.autoplayEnabled);
  }

  togglePlay() {
    switch (this.outputTarget.kind) {
      case 'jukebox': {
        const playing = this.outputTarget.status?.playing ?? this.isPlaying;
        void this.runJukeboxCommand({ action: playing ? 'stop' : 'start' });
        return;
      }
      case 'local':
        break;
      default:
        return assertNever(this.outputTarget);
    }
    if (!this.audio) return;
    if (this.isPlaying) {
      this.audio.pause();
      return;
    }
    if (this._pendingResumePosition !== null && this.currentTrack) {
      const resumeAt = this._pendingResumePosition;
      const track = this.currentTrack;
      this._pendingResumePosition = null;
      this.hasResumablePosition = false;
      void this.resumeRestoredTrack(track, resumeAt);
      return;
    }
    this.audio.play().catch(logPlaybackError);
  }

  private async resumeRestoredTrack(track: QueuedTrack, positionSeconds: number) {
    if (!this.audio) return;
    try {
      this.beginScrobbleSession(track.id);
      await this.updateGainForCurrent();
      const url = await this.resolvePlayUrl(track);
      this.currentIsLocal = url.startsWith('file://') || this._localTrackIds.has(track.id);
      this._seekAfterLoad = positionSeconds;
      if (!(await this.setAudioSrc(url))) {
        this._seekAfterLoad = null;
        return;
      }
      if (Number.isFinite(this.audio.duration) && this.audio.duration > 0) {
        const clamped = Math.min(positionSeconds, Math.max(0, this.audio.duration - 1));
        this._seekAfterLoad = null;
        this.audio.seek(clamped);
        this.currentTime = clamped;
      }
      this.updateMediaSession();
      await this.audio.play();
    } catch (e) {
      logPlaybackError(e);
    }
  }

  async playNext() {
    switch (this.outputTarget.kind) {
      case 'jukebox': {
        const len = this.outputTarget.status?.entries.length ?? this.queue.length;
        if (len === 0) return;
        const curr = this.outputTarget.status?.currentIndex ?? this.currentIndex ?? 0;
        const nextIdx = curr + 1 < len ? curr + 1 : 0;
        await this.runJukeboxCommand(
          { action: 'skip', index: nextIdx, offset: 0 },
          { refreshPlaylist: true },
        );
        return;
      }
      case 'local':
        break;
      default:
        return assertNever(this.outputTarget);
    }
    const next = await this.qm.next();
    if (next) {
      void this.playAtCurrent(next);
      return;
    }
    if (
      this.autoplayEnabled &&
      this.repeat === 'off' &&
      this.currentTrack &&
      this.currentTrack.id !== 'local' &&
      auth.serverUrl &&
      !this._autoplayInFlight
    ) {
      void this.appendAndPlayAutoplay(this.currentTrack);
    }
  }

  private async appendAndPlayAutoplay(seed: QueuedTrack) {
    if (!this.audio || this._autoplayInFlight) return;
    this._autoplayInFlight = true;
    try {
      const existingIds = this.queue.map((t) => t.id);
      let candidates: TrackRow[] = [];
      try {
        const res = await getSimilarSongs(seed.id, 10);
        if (res.source === 'server' && res.tracks.length > 0) {
          candidates = res.tracks.filter((t) => !existingIds.includes(t.id));
        }
      } catch {
        // Offline or server lacks getSimilarSongs2 — try local library match below
      }

      if (candidates.length === 0) {
        const seedMeta = this._trackMeta.get(seed.id);
        const albums = await getAllAlbums(30, 0).catch(() => []);
        const matching = albums.filter(
          (a) =>
            (seedMeta?.genre && a.genre === seedMeta.genre) ||
            (seedMeta?.artist_id && a.artist_id === seedMeta.artist_id),
        );
        const poolAlbums = matching.length > 0 ? matching : albums;
        for (const alb of poolAlbums.slice(0, 4)) {
          const tracks = await getTracksByAlbum(alb.id).catch(() => []);
          for (const t of tracks) {
            if (!existingIds.includes(t.id)) {
              candidates.push(t);
              existingIds.push(t.id);
            }
            if (candidates.length >= 5) break;
          }
          if (candidates.length >= 5) break;
        }
      }

      const toAdd = candidates.slice(0, 5);
      if (toAdd.length === 0) return;

      this.captureTrackMeta(toAdd);
      for (const track of toAdd) {
        const queued = this.router.toQueuedTrack(track);
        const { url, isLocal } = await this.router.resolveSource(track).catch(() => ({
          url: '',
          isLocal: false,
        }));
        if (!url) continue;
        if (isLocal) this._localTrackIds.add(track.id);
        this.rememberUrl(queued.id, url);
        await this.qm.add(queued);
      }
      this.syncState();
      const next = await this.qm.next();
      if (next) {
        toast.showToast({
          type: 'info',
          title: 'Autoplay active',
          message: `Playing ${next.title} next`,
        });
        await this.playAtCurrent(next);
      }
    } catch (e) {
      logPlaybackError(e);
    } finally {
      this._autoplayInFlight = false;
    }
  }

  async playPrevious(seekThreshold = 3) {
    switch (this.outputTarget.kind) {
      case 'jukebox': {
        const len = this.outputTarget.status?.entries.length ?? this.queue.length;
        if (len === 0) return;
        const curr = this.outputTarget.status?.currentIndex ?? this.currentIndex ?? 0;
        const pos = this.outputTarget.status?.positionSecs ?? this.currentTime;
        if (pos > seekThreshold) {
          await this.runJukeboxCommand({ action: 'skip', index: curr, offset: 0 });
          return;
        }
        const prevIdx = curr > 0 ? curr - 1 : len - 1;
        await this.runJukeboxCommand(
          { action: 'skip', index: prevIdx, offset: 0 },
          { refreshPlaylist: true },
        );
        return;
      }
      case 'local':
        break;
      default:
        return assertNever(this.outputTarget);
    }
    if (!this.audio) return;

    if (this.audio.currentTime > seekThreshold) {
      this.audio.seek(0);
      return;
    }

    const prev = await this.qm.previous();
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
    // The ReplayGain the controller applies is the core's answer, and it is
    // applied when the engine *opens* the track — so it has to be here before
    // the load, not after it.
    await this.updateGainForCurrent();
    // Ticket 18: a URL resolved by the prefetcher is used as-is — the id +
    // server checks are the invalidation (queue change / server switch miss).
    const url = this.takePrefetch(track) ?? (await this.resolvePlayUrl(track));
    this.currentIsLocal = url.startsWith('file://') || this._localTrackIds.has(track.id);
    this.syncState();
    if (!(await this.setAudioSrc(url))) return;
    this.audio?.play().catch(logPlaybackError);
  }

  async toggleShuffle() {
    switch (this.outputTarget.kind) {
      case 'jukebox':
        await this.shuffleJukebox();
        return;
      case 'local':
        break;
      default:
        return assertNever(this.outputTarget);
    }
    await this.qm.toggleShuffle();
    this.shuffle = this.qm.shuffle;
    this.queue = this.qm.queue;
    if (this.qm.currentTrack) {
      this.currentTrack = this.qm.currentTrack;
      void this.updateGainForCurrent();
    }
    this.reportMpris();
  }

  async toggleRepeat() {
    await this.qm.toggleRepeat();
    this.repeat = this.qm.repeat;
    this.reportMpris();
  }

  /** Equal-power fade on seek: dip to 0, seek, ramp back. */
  seek(time: number) {
    switch (this.outputTarget.kind) {
      case 'jukebox': {
        const idx = this.outputTarget.status?.currentIndex ?? this.currentIndex;
        if (idx === null || idx < 0) return;
        const clamped = Math.max(0, Math.round(time));
        this.currentTime = clamped;
        void this.runJukeboxCommand({ action: 'skip', index: idx, offset: clamped });
        return;
      }
      case 'local':
        break;
      default:
        return assertNever(this.outputTarget);
    }
    if (!this.audio) return;
    this.cancelCrossfade();
    this._pendingResumePosition = null;
    this._seekAfterLoad = null;
    this.hasResumablePosition = false;
    // Reported once the seek actually lands (below), so MPRIS `Seeked`
    // carries the new position rather than the old one.
    this._mprisSeeked = true;
    if (!this.audio.supportsVolume) {
      // Fading a controller whose volume does nothing would seek while
      // pretending to duck — just seek.
      this.audio.seek(time);
      this.currentTime = time;
      this.persistPositionNow();
      this.reportMpris();
      return;
    }
    const target = this.controllerVolume;
    const steps = 6;
    let i = 0;
    const down = () => {
      if (i >= steps) {
        this.audio?.seek(time);
        this.currentTime = time;
        this.persistPositionNow();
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
    switch (this.outputTarget.kind) {
      case 'jukebox':
        void this.runJukeboxCommand({ action: 'setGain', gain: clamped });
        return;
      case 'local':
        break;
      default:
        return assertNever(this.outputTarget);
    }
    this.applyVolume();
    setVolumePreference(clamped);
    this.reportMpris();
  }

  /** Transient volume scalar driven by SleepTimerStore during wind-down. */
  setSleepGainMultiplier(mult: number) {
    if (!Number.isFinite(mult)) return;
    this.sleepGainMultiplier = Math.max(0, Math.min(1, mult));
    this.applyVolume();
  }

  /** Apply 10-band EQ curve + preamp headroom to active audio controller. */
  setEqProfile(gainsDb: number[], preampDb = acoustic.effectivePreampDb) {
    this.audio?.setPreampGain?.(preampDb);
    this.audio?.setEqBands?.(gainsDb);
  }

  /** Apply 10-band EQ curve to active audio controller. */
  setEqBands(gainsDb: number[]) {
    this.audio?.setEqBands?.(gainsDb);
  }

  /** Persist and apply audio jitter buffer profile (`standard` or `high_stability`). */
  async setBufferProfile(profile: BufferProfileMode): Promise<void> {
    this.bufferProfile = profile;
    setBufferProfilePreference(profile);
    if (this.audio?.setBufferProfile) {
      try {
        await this.audio.setBufferProfile(profile);
      } catch (e) {
        logPlaybackError(e);
      }
    } else if (this.controllerKind !== 'engine') {
      await invoke('set_audio_buffer_profile', { profile }).catch(() => {});
    }
  }

  /** Recompute ReplayGain factor (call after mode change). */
  refreshReplayGain() {
    void this.updateGainForCurrent();
  }

  /**
   * The ReplayGain the core decided for a track.
   *
   * **The rule is the core's** — which tag the mode picks, and what a missing
   * tag means — so the webview asks it and takes the answer. The answer is
   * cached against the mode that produced it, because a track's tags do not
   * change and the question is asked once per track.
   */
  private async gainFor(track: QueuedTrack | null): Promise<{
    settings: EngineReplayGain;
    factor: number;
  }> {
    if (!track) return { settings: { ...NO_REPLAY_GAIN }, factor: 1 };
    const mode = getReplayGainMode();
    const key = `${mode}:${track.id}`;
    const asked = this._gainDecisions.get(key);
    if (asked) return asked;
    const pending = (async () => {
      try {
        const decision = await replayGainDecision(mode, track.id);
        return {
          settings: toEngineReplayGain(decision),
          // An element's volume is 0..1, so the element's own ceiling applies
          // to the gain the core resolved. The engine applies it as it is, and
          // can therefore normalise a quiet track *up*.
          factor: Math.max(0, Math.min(1, decision.linear_gain)),
        };
      } catch {
        // The core could not answer. Play the track as it is rather than
        // refusing to play it: a missing gain is not a missing track. The
        // answer is not cached, so a later attempt can try again.
        this._gainDecisions.delete(key);
        return { settings: { ...NO_REPLAY_GAIN }, factor: 1 };
      }
    })();
    this._gainDecisions.set(key, pending);
    return pending;
  }

  private async updateGainForCurrent() {
    const t = this.currentTrack;
    const { settings, factor } = await this.gainFor(t);
    // The track may have moved on while the core was answering.
    const id = t?.id ?? null;
    if ((this.currentTrack?.id ?? null) !== id) return;
    this._gainFactor = factor;
    // A controller that applies ReplayGain itself takes the decision in dB —
    // the core's answer, told once per track (19f-d-3). It is applied when
    // the engine *opens* a track, so this has to have run before the load:
    // every caller here (syncState, the controller swap, the mode change)
    // does. The queued next track carries its own settings in `queueNext`.
    this.audio?.setReplayGain?.(settings);
    this.applyVolume();
  }

  /**
   * The volume the *controller* should be at: the user's, times the ReplayGain
   * factor — unless the controller applies ReplayGain itself, in which case
   * folding the factor in here too would apply the track's gain twice (19f-d-3).
   */
  private get controllerVolume(): number {
    const gain = this.audio?.appliesReplayGain ? 1 : this._gainFactor;
    return Math.max(0, Math.min(1, this.volume * gain * this.sleepGainMultiplier));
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
    if (!next || !this.urlFor(next.id)) return;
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
            // engine opens this stream before anything plays it. The core
            // decides it, the same way it decides the playing track's.
            const { settings } = await this.gainFor(next);
            await controller.queueNext?.(url, transition, seconds, settings);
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

  /** The URL resolved for a track, or '' when there is none for this server. */
  private urlFor(trackId: string): string {
    const entry = this._urls.get(trackId);
    if (!entry) return '';
    return entry.server === this.serverKey() ? entry.url : '';
  }

  /** Remember the URL resolved for a track, for this server. */
  private rememberUrl(trackId: string, url: string) {
    if (!url) return;
    this._urls.set(trackId, { url, server: this.serverKey() });
  }

  /**
   * Remember the URLs the caller handed over.
   *
   * A queued track may carry the URL it was resolved to — the webview's own
   * field, which the core's queue never holds. Remembering it keeps the
   * fallback in `resolvePlayUrl` working: a track whose resolution fails
   * still has the URL it was queued with.
   */
  private rememberUrls(tracks: QueuedTrack[]) {
    for (const track of tracks) {
      if (track.url) this.rememberUrl(track.id, track.url);
    }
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
    if (!next || !this.urlFor(next.id)) return;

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

  /**
   * The track that would play next.
   *
   * The core answers this — the same answer the cursor would give, without
   * moving it — so the prefetcher and the crossfade look at the same track
   * the queue will actually play, rather than at a rule copied here.
   */
  private peekNextTrack(): QueuedTrack | null {
    return this.qm.peekNext;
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

  private async finishCrossfade(next: QueuedTrack, outEl: HTMLAudioElement) {
    const pos = outEl.currentTime;
    const resumeUrl = outEl.currentSrc || outEl.src || this.urlFor(next.id);
    this.audio?.pause();
    // The cursor moves **before** the hand-off is scheduled: the guard below
    // checks that the queue still points at the track being handed over, and
    // the queue now answers over a round trip. Moving it first makes the
    // guard see the track the queue points at, whatever the task ordering
    // turns out to be.
    await this.qm.next();
    this.syncState();
    this.beginScrobbleSession(next.id);
    this.updateMediaSession();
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
  }

  /**
   * A track change the controller did not load — the engine's gapless seam, or
   * the end of its crossfade (19f-d-3). The audio is already playing the next
   * track, so this is the *advance without the load*: finish the accounts for the
   * track that just ended, move the queue pointer, and re-arm the boundary.
   *
   * `generation` is only carried for the log line; the change itself is the event.
   */
  private async handleTrackChange(generation: number) {
    // `currentTime` is still the finished track's last known position: the
    // controller emits this before it overwrites the position with the new
    // track's first progress tick.
    this.maybeRecordPlay(this.currentTime);
    // What we handed the engine for this boundary. If it is not the track the
    // queue now points at, the queue was edited mid-fade and the audible track
    // is one the listener no longer asked for — which would otherwise be
    // *scrobbled under the wrong id* below, not merely mislabelled.
    const handed = this._prefetch?.id ?? null;
    const next = await this.qm.next();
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

  async removeFromQueue(index: number) {
    switch (this.outputTarget.kind) {
      case 'jukebox':
        await this.runJukeboxCommand({ action: 'remove', index }, { refreshPlaylist: true });
        return;
      case 'local':
        break;
      default:
        return assertNever(this.outputTarget);
    }
    if (index < 0 || index >= this.qm.queue.length) return;
    const removingCurrent = index === this.qm.currentIndex;
    await this.qm.remove(index);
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

  async moveTrack(fromIndex: number, toIndex: number) {
    if (this.outputTarget.kind === 'jukebox') return;
    await this.qm.move(fromIndex, toIndex);
    this.syncState();
  }

  async addToQueue(track: TrackRow) {
    switch (this.outputTarget.kind) {
      case 'jukebox':
        this.captureTrackMeta([track]);
        await this.runJukeboxCommand({ action: 'add', songIds: [track.id] }, { refreshPlaylist: true });
        return;
      case 'local':
        break;
      default:
        return assertNever(this.outputTarget);
    }
    if (!this.audio) return;
    let url: string;
    let isLocal: boolean;
    try {
      ({ url, isLocal } = await this.router.resolveSource(track));
    } catch (e) {
      logPlaybackError(e);
      toast.showToast({
        type: 'error',
        title: 'Could not add to queue',
        message: `Could not resolve a stream for ${track.title}`,
      });
      return;
    }
    this.captureTrackMeta([track]);
    if (isLocal) this._localTrackIds.add(track.id);
    const queued = this.router.toQueuedTrack(track);
    this.rememberUrl(queued.id, url);
    this.rememberUrls([queued]);
    await this.qm.add(queued);
    this.syncState();
  }

  async playNextInQueue(track: TrackRow) {
    if (!this.audio) return;
    if (!this.currentTrack || this.qm.queue.length === 0) {
      await this.playTrack(track);
      return;
    }
    let url: string;
    let isLocal: boolean;
    try {
      ({ url, isLocal } = await this.router.resolveSource(track));
    } catch (e) {
      logPlaybackError(e);
      toast.showToast({
        type: 'error',
        title: 'Could not queue track next',
        message: `Could not resolve a stream for ${track.title}`,
      });
      return;
    }
    this.captureTrackMeta([track]);
    if (isLocal) this._localTrackIds.add(track.id);
    const queued = this.router.toQueuedTrack(track);
    this.rememberUrl(queued.id, url);
    this.rememberUrls([queued]);
    await this.qm.add(queued);
    const addedIndex = this.qm.queue.length - 1;
    const targetIndex = (this.qm.currentIndex ?? -1) + 1;
    if (addedIndex > targetIndex) {
      await this.qm.move(addedIndex, targetIndex);
    }
    this.syncState();
    toast.showToast({
      type: 'success',
      title: 'Playing next',
      message: track.title,
    });
  }

  async clearUpcoming() {
    const currentIdx = this.qm.currentIndex ?? -1;
    for (let i = this.qm.queue.length - 1; i > currentIdx; i--) {
      await this.qm.remove(i);
    }
    this.syncState();
  }

  getTrackMeta(trackId: string | null | undefined) {
    if (!trackId) return null;
    return this._trackMeta.get(trackId) ?? null;
  }

  /**
   * The source format from the decoder when the native engine is playing, or
   * `null` so callers fall back to metadata. Uses live data so the readout
   * cannot claim a codec the engine did not actually decode.
   */
  get liveTrackFormat(): ParsedTrackAudio | null {
    const live = this.liveSource;
    if (!live) return null;
    return liveSourceToFormat(live, this.getTrackMeta(this.currentTrack?.id));
  }

  get upcomingDurationSeconds(): number {
    if (!this.currentTrack || this.queue.length === 0) return 0;
    const idx = this.currentIndex ?? this.queue.findIndex((t) => t.id === this.currentTrack?.id);
    if (idx < 0) return 0;
    const currentRemaining = Math.max(0, (this.duration || this.currentTrack.duration || 0) - this.currentTime);
    let upcoming = 0;
    for (let i = idx + 1; i < this.queue.length; i++) {
      upcoming += Math.max(0, this.queue[i]?.duration ?? 0);
    }
    return currentRemaining + upcoming;
  }

  private captureTrackMeta(tracks: TrackRow[]) {
    for (const t of tracks) {
      if (!t?.id) continue;
      this._trackMeta.set(t.id, {
        album: t.album ?? null,
        album_id: t.album_id ?? null,
        artist_id: t.artist_id ?? null,
        bit_rate: t.bit_rate ?? null,
        path: t.path ?? null,
        genre: t.genre ?? null,
        bit_depth: t.bit_depth ?? null,
        sampling_rate: t.sampling_rate ?? null,
        channel_count: t.channel_count ?? null,
        suffix: t.suffix ?? null,
      });
    }
  }

  async clearQueue() {
    switch (this.outputTarget.kind) {
      case 'jukebox':
        await this.clearJukebox();
        return;
      case 'local':
        break;
      default:
        return assertNever(this.outputTarget);
    }
    this.cancelCrossfade();
    this._pendingResumePosition = null;
    this._seekAfterLoad = null;
    this.hasResumablePosition = false;
    clearSavedPlaybackPosition(this.serverKey());
    if (this.audio) {
      this.audio.pause();
    }
    await this.qm.clear();
    this.syncState();
    this.currentTrack = null;
    this.isPlaying = false;
    this.updateMediaSession();
  }

  async playTrackInQueue(index: number) {
    switch (this.outputTarget.kind) {
      case 'jukebox':
        await this.runJukeboxCommand({ action: 'skip', index, offset: 0 });
        await this.runJukeboxCommand({ action: 'start' }, { refreshPlaylist: true });
        return;
      case 'local':
        break;
      default:
        return assertNever(this.outputTarget);
    }
    const track = await this.qm.jumpTo(index);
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
    this.currentIndex = this.qm.currentIndex;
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
      void this.updateGainForCurrent();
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
      await saveQueueState(
        tracks,
        this.qm.currentIndex ?? -1,
        this.qm.shuffle,
        this.qm.repeat,
      );
      void this.persistServerQueue();
    } catch (e) {
      console.error('Failed to persist queue:', sanitizeErrorMessage(e));
    }
  }

  /**
   * Publish the queue to the server for cross-client handoff (Subsonic
   * `savePlayQueue`). Best effort: offline is a normal state here, and the
   * local copy already holds the queue.
   */
  private async persistServerQueue() {
    const current = this.qm.currentTrack;
    if (!current || current.id === 'local') return;
    const songIds = this.qm.queue.filter((t) => t.id !== 'local').map((t) => t.id);
    if (songIds.length === 0) return;
    const saved = getSavedPlaybackPosition(this.serverKey());
    const positionMs =
      saved && saved.trackId === current.id ? Math.round(saved.positionSeconds * 1000) : 0;
    this._lastServerQueueSaveAt = Date.now();
    try {
      await saveServerPlayQueue(songIds, current.id, positionMs);
    } catch {
      // The server is unreachable or too old; the local queue is unaffected.
    }
  }

  async restoreQueue() {
    try {
      // Local first: it is the offline fallback and carries this device's
      // shuffle/repeat preferences (Subsonic stores neither).
      const state = await loadQueueState();
      // The server queue is the cross-client session: if another client wrote
      // it, that is where the user left off, including how far in.
      const server = await loadServerPlayQueue().catch(() => null);

      // Prune before adoption: the core is handed the local row the player
      // would actually restore, never a stale one.
      if (state && Array.isArray(state.tracks) && state.tracks.length > 0) {
        const rawJson = await loadQueueTrackJson();
        if (rawJson) {
          const prunedJson = await pruneStaleQueueState(rawJson);
          if (prunedJson !== rawJson) {
            const parsed: unknown = JSON.parse(prunedJson);
            const prunedTracks: QueuedTrackDto[] = Array.isArray(parsed) ? parsed : [];
            await saveQueueState(prunedTracks, state.index, state.shuffle, state.repeat_mode);
            state.tracks = prunedTracks;
          }
        }
      }

      const local: PersistedQueue | null =
        state && Array.isArray(state.tracks) && state.tracks.length > 0
          ? {
              tracks: state.tracks,
              index: state.index,
              shuffle: state.shuffle,
              repeat: state.repeat_mode as RepeatMode,
            }
          : null;
      const serverQueue: ServerQueue | null =
        server && Array.isArray(server.tracks) && server.tracks.length > 0
          ? {
              tracks: server.tracks,
              index: typeof server.index === 'number' ? server.index : null,
              position_ms: typeof server.position_ms === 'number' ? server.position_ms : 0,
            }
          : null;

      const adopted = await adoptQueueState(local, serverQueue);
      if (!adopted) return;

      if (await this.applyAdopted(adopted)) {
        // Make the offline copy match the session we just adopted.
        if (adopted.source === 'server') void this.persistQueue();
        return;
      }

      // A server session whose tracks no longer resolve must not cost the
      // user the local fallback: ask the core for the local row alone.
      if (adopted.source === 'server') {
        const localOnly = await adoptQueueState(local, null);
        if (localOnly) await this.applyAdopted(localOnly);
      }
    } catch (e) {
      console.error('Failed to restore queue:', sanitizeErrorMessage(e));
    }
  }

  /**
   * Resolve an adopted queue and make it live. The local saved-position
   * store still supplies the resume point for a local row; a server position
   * arrived with the adoption.
   */
  private async applyAdopted(adopted: AdoptedQueue): Promise<boolean> {
    const savedPos =
      adopted.source === 'local' ? getSavedPlaybackPosition(this.serverKey()) : null;
    const resumeSeconds =
      adopted.resume_seconds ??
      (savedPos && savedPos.positionSeconds > 0 ? savedPos.positionSeconds : null);
    const resumeTrackId =
      adopted.resume_seconds !== null ? adopted.resume_track_id : (savedPos?.trackId ?? null);

    return this.restoreTracks(
      adopted.tracks,
      adopted.index,
      adopted.shuffle,
      adopted.repeat,
      resumeSeconds,
      resumeTrackId,
    );
  }

  /**
   * Resolve the tracks and adopt them as the live queue. Returns false when
   * none of them resolve (the queue is left as it was).
   */
  private async restoreTracks(
    tracks: QueuedTrackDto[],
    index: number,
    shuffle: boolean,
    repeat: RepeatMode,
    resumeSeconds: number | null,
    resumeTrackId: string | null,
  ): Promise<boolean> {
    // Re-resolve stream sources at restore time (DTO has no url field).
    const validTracks: QueuedTrack[] = [];
    for (const t of tracks) {
      if (!t.id || t.id === 'local') continue;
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
        title: t.title,
        artist: t.artist,
        duration: t.duration,
        cover_art: t.cover_art,
        starred: t.starred,
      });
      // The URL the persisted row carried is resolved again below; the queue
      // itself never holds one.
      this.rememberUrl(t.id, url);
    }

    if (validTracks.length === 0) return false;

    // The lower bound is a type conversion (the core takes an index that
    // cannot be negative); the upper bound is the core's rule, and the core
    // is where it lives.
    await this.qm.restore(validTracks, Math.max(index, 0), shuffle, repeat);

    this.shuffle = this.qm.shuffle;
    this.repeat = this.qm.repeat;
    this.syncState();
    if (
      resumeSeconds !== null &&
      resumeSeconds > 0 &&
      this.currentTrack &&
      (resumeTrackId === null || this.currentTrack.id === resumeTrackId) &&
      (this.currentTrack.duration <= 0 || resumeSeconds < this.currentTrack.duration - 2)
    ) {
      this._pendingResumePosition = resumeSeconds;
      this.currentTime = resumeSeconds;
      this.duration = this.currentTrack.duration || this.duration;
      this.hasResumablePosition = true;
    }
    this.updateMediaSession();
    return true;
  }

  private persistPositionNow() {
    const t = this.currentTrack;
    if (!t || t.id === 'local') return;
    if (this._pendingResumePosition !== null) return;
    if (!Number.isFinite(this.currentTime) || this.currentTime <= 0) return;
    this._lastSavedPosAt = Date.now();
    setSavedPlaybackPosition(this.serverKey(), t.id, this.currentTime);
  }

  destroy() {
    this.stopJukeboxPolling();
    this._mediaSessionCleanup?.();
    this._mediaSessionCleanup = null;
    this._eqUnsub?.();
    this._eqUnsub = null;
    this._mprisCleanup?.();
    this._mprisCleanup = null;
    this._androidMediaCleanup?.();
    this._androidMediaCleanup = null;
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
