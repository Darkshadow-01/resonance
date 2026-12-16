import { sanitizeErrorMessage } from '../utils/redact';
import { NO_REPLAY_GAIN, type EngineReplayGain } from '../services/replaygain';
import { getBufferProfilePreference, type BufferProfileMode } from '../services/prefs';
import type { AudioDeviceInfo } from './acoustic.svelte';
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

export interface BufferedRange {
  start: number;
  end: number;
}

export interface AudioController {
  setSrc(url: string): void;
  play(): Promise<void>;
  pause(): void;
  seek(time: number): void;
  setVolume(vol: number): void;
  setPlaybackRate(rate: number): void;

  /**
   * Whether `setVolume` actually affects audio output. When false, callers
   * must not ramp volume (seek dip, crossfade) and the UI should disable the
   * volume control with an explanation instead of showing a dead slider.
   */
  readonly supportsVolume: boolean;
  /**
   * Whether `setPlaybackRate` actually affects audio output. When false, the
   * UI should disable the speed control rather than silently no-op.
   */
  readonly supportsPlaybackRate: boolean;

  onTimeUpdate(cb: (time: number) => void): () => void;
  onLoadedMetadata(cb: (duration: number) => void): () => void;
  onPlay(cb: () => void): () => void;
  onPause(cb: () => void): () => void;
  onEnded(cb: () => void): () => void;
  onProgress(cb: (buffered: BufferedRange[]) => void): () => void;
  onError(cb: (message: string) => void): () => void;
  onStalled(cb: () => void): () => void;

  /**
   * Release native listeners held by this controller. Called when the player
   * swaps backends (768px crossing) so a discarded controller cannot keep a
   * plugin-side handler alive. Optional: the HTML controller owns nothing.
   */
  dispose?(): void;

  readonly currentTime: number;
  readonly duration: number;
  readonly paused: boolean;

  // ---------------------------------------------------------------------------
  // Capabilities a controller may have and another may not
  //
  // All optional, so the HTML and native controllers keep their contract exactly
  // as it was. They exist because the native engine (ADR-0005) can do three
  // things neither of those two can, and a caller that assumes them of a
  // controller that lacks them would either double-apply a gain or layer two
  // crossfades — two bugs the flags make impossible rather than unlikely.
  // ---------------------------------------------------------------------------

  /**
   * Whether this controller **applies ReplayGain itself**. When true, callers
   * must not fold a gain factor into `setVolume`: it has already been applied
   * per track (peak-aware, in the pipeline), and doing both applies it twice.
   */
  readonly appliesReplayGain?: boolean;
  /**
   * Whether this controller **joins its own tracks** (gapless, crossfade). When
   * true the player hands it the next track with {@link queueNext} instead of
   * running its own crossfade — two of them would be layered on one another, and
   * only one is measured.
   */
  readonly handlesTransitions?: boolean;
  /** The ReplayGain decision to apply to the tracks this controller plays next. */
  setReplayGain?(settings: EngineReplayGain): void;
  /** The equaliser's ten bands, in dB (flat is all zeros). */
  setEqBands?(gainsDb: number[]): void;
  /** Optional preamp gain before the EQ chain, in dB (e.g., negative headroom for clip protection). */
  setPreampGain?(db: number): void;
  /**
   * Say what plays when this track runs out, and how the two should join.
   *
   * `replayGain` is the **queued** track's own decision, not the playing track's:
   * the engine opens this stream at queue time (that is what makes the seam
   * gapless), so the gain has to be the one that belongs to it.
   */
  queueNext?(
    url: string,
    transition: TransitionName,
    crossfadeSeconds: number,
    replayGain: EngineReplayGain,
  ): Promise<void>;
  /** Forget a queued next track — the caller is about to load something else. */
  clearNext?(): Promise<void>;
  /** A different track started playing: a gapless seam, or the end of a crossfade. */
  onTrackChange?(cb: (generation: number) => void): () => void;
  /** The gain the controller actually applied to the track it last opened, in dB. */
  onGainApplied?(cb: (gainDb: number) => void): () => void;
  /** Active hardware output device info (native engine controller only). */
  readonly deviceInfo?: AudioDeviceInfo | null;
  /** Emitted when the active output device metadata updates. */
  onDeviceChange?(cb: (device: AudioDeviceInfo | null) => void): () => void;
  /**
   * The codec/sample shape the engine actually decoded. Emitted on every load,
   * so the UI can name the source instead of inferring it from the filename.
   */
  onTrackFormat?(cb: (info: EngineTrackPayload) => void): () => void;
  /** Emitted when the engine's ring occupancy, underruns, or buffer profile changes. */
  onBufferTelemetry?(cb: (status: EngineStatusPayload) => void): () => void;
  /** Update engine buffer stability profile (`standard` or `high_stability`). */
  setBufferProfile?(profile: BufferProfileMode): Promise<void>;
}

/**
 * How two tracks join when one runs out.
 *
 * `hardCut` is deliberately absent: a hard cut is a *load* while something else
 * plays, not a seam, and the engine refuses to guess between the two (ADR-0005
 * item 54).
 */
export type TransitionName = 'gapless' | 'crossfade';

/** The engine's state, as its events and its status command report it. */
export type EnginePlaybackState =
  'idle' | 'loading' | 'ready' | 'playing' | 'paused' | 'ended' | 'failed';

/** A progress tick from the engine (event `audio-progress`). */
export interface EngineProgressPayload {
  positionSeconds: number;
  /** `null` when the container declares no length — a stream can. */
  durationSeconds: number | null;
  trackGeneration: number;
}

/** The engine's whole visible state (`audio-state`, and the status command). */
export interface EngineStatusPayload extends EngineProgressPayload {
  state: EnginePlaybackState;
  /** Short reads since the engine started: the producer's own stall counter. */
  underruns: number;
  hasNext: boolean;
  bufferProfile?: BufferProfileMode;
  bufferTargetMs?: number;
  ringCapacityFrames?: number;
  ringAvailableFrames?: number;
  ringOccupancyPct?: number;
  streamErrors?: number;
}

/** A track change (`audio-track-change`) — a seam, a load, or the end of a fade. */
export interface EngineTrackChangePayload {
  trackGeneration: number;
  durationSeconds: number | null;
}

/** What the engine learned when it opened a track (`audio_engine_load`). */
export interface EngineTrackPayload {
  sampleRate: number;
  channels: number;
  /** The codec the decoder used, e.g. `"flac"` or `"pcm_s24le"`. */
  codec: string;
  /** Bits per source sample; `null` when the container declares none. */
  bitsPerSample: number | null;
  durationSeconds: number | null;
  device: AudioDeviceInfo;
  /** The gain actually applied, after the preamp and after clip prevention. */
  gainDb: number;
  /** Active channel mapping label (e.g. `"5.1 -> Stereo (BS.775)"`), or `null`. */
  channelTransform?: string | null;
}

/**
 * The native engine's command names (slice 19f-d-1).
 *
 * Constants rather than literals at the call sites, mirroring the `EVENT_*`
 * constants the Rust side holds: a rename then needs one edit per language
 * instead of a grep for a string that looks like every other string.
 */
export const ENGINE_COMMANDS = {
  start: 'audio_engine_start',
  shutdown: 'audio_engine_shutdown',
  load: 'audio_engine_load',
  play: 'audio_engine_play',
  pause: 'audio_engine_pause',
  seek: 'audio_engine_seek',
  stop: 'audio_engine_stop',
  setVolume: 'audio_engine_set_volume',
  setEqBands: 'audio_engine_set_eq_bands',
  queueNext: 'audio_engine_queue_next',
  clearNext: 'audio_engine_clear_next',
  status: 'audio_engine_status',
  setBufferProfile: 'set_audio_buffer_profile',
} as const;

/** The native engine's event names — the Rust `EVENT_*` constants, spelled once. */
export const ENGINE_EVENTS = {
  progress: 'audio-progress',
  state: 'audio-state',
  trackChange: 'audio-track-change',
  ended: 'audio-ended',
} as const;

/**
 * Did the stream URL answer at all? (slice 14)
 *
 * A no-cors HEAD cannot read the status — the response is opaque — but it
 * cleanly splits "some HTTP response arrived" from "the connection never
 * completed", which is exactly the ambiguity MEDIA_ERR_SRC_NOT_SUPPORTED
 * carries on WebKitGTK (server outage and dead codec both surface as code 4).
 */
export async function probeStreamReachability(url: string): Promise<boolean> {
  try {
    await fetch(url, { method: 'HEAD', mode: 'no-cors', signal: AbortSignal.timeout(3_000) });
    return true;
  } catch {
    return false;
  }
}

const HTML_EQ_FREQUENCIES = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000] as const;

export class HtmlAudioController implements AudioController {
  private el: HTMLAudioElement;
  private audioCtx: AudioContext | null = null;
  private mediaSource: MediaElementAudioSourceNode | null = null;
  private preampNode: GainNode | null = null;
  private eqFilters: BiquadFilterNode[] = [];
  private eqFailed = false;
  private pendingPreampDb = 0;

  /** The element exposes both controls natively. */
  readonly supportsVolume = true;
  readonly supportsPlaybackRate = true;

  constructor(el: HTMLAudioElement) {
    this.el = el;
  }

  private ensureEqGraph(): boolean {
    if (this.eqFailed) return false;
    if (this.audioCtx && this.eqFilters.length === HTML_EQ_FREQUENCIES.length) return true;
    if (typeof window === 'undefined') return false;
    const AudioCtx =
      window.AudioContext ??
      (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!AudioCtx) return false;
    try {
      const ctx = new AudioCtx();
      const source = ctx.createMediaElementSource(this.el);
      const preamp = ctx.createGain();
      preamp.gain.value = Math.pow(10, Math.max(-18, Math.min(0, this.pendingPreampDb)) / 20);
      source.connect(preamp);
      const filters: BiquadFilterNode[] = [];
      let prev: AudioNode = preamp;
      for (const freq of HTML_EQ_FREQUENCIES) {
        const filter = ctx.createBiquadFilter();
        filter.type = 'peaking';
        filter.frequency.value = freq;
        filter.Q.value = 1.4;
        filter.gain.value = 0;
        prev.connect(filter);
        prev = filter;
        filters.push(filter);
      }
      prev.connect(ctx.destination);
      this.audioCtx = ctx;
      this.mediaSource = source;
      this.preampNode = preamp;
      this.eqFilters = filters;
      return true;
    } catch {
      this.eqFailed = true;
      return false;
    }
  }

  setEqBands(gainsDb: number[]) {
    if (!Array.isArray(gainsDb)) return;
    const clamped = HTML_EQ_FREQUENCIES.map((_, i) => {
      const raw = gainsDb[i];
      return typeof raw === 'number' && Number.isFinite(raw) ? Math.max(-12, Math.min(12, raw)) : 0;
    });
    const isFlat =
      clamped.every((g) => Math.abs(g) < 0.01) && Math.abs(this.pendingPreampDb) < 0.01;
    if (isFlat && !this.audioCtx) return;
    if (!this.ensureEqGraph()) return;
    for (let i = 0; i < this.eqFilters.length; i++) {
      this.eqFilters[i]!.gain.value = clamped[i] ?? 0;
    }
  }

  setPreampGain(db: number) {
    const clamped = Number.isFinite(db) ? Math.max(-18, Math.min(0, db)) : 0;
    this.pendingPreampDb = clamped;
    if (Math.abs(clamped) < 0.01 && !this.audioCtx) return;
    if (!this.ensureEqGraph() || !this.preampNode) return;
    this.preampNode.gain.value = Math.pow(10, clamped / 20);
  }

  setSrc(url: string) {
    this.el.src = url;
  }

  async play() {
    if (this.audioCtx && this.audioCtx.state === 'suspended') {
      void this.audioCtx.resume().catch(() => {});
    }
    await this.el.play();
  }

  pause() {
    this.el.pause();
  }

  seek(time: number) {
    this.el.currentTime = time;
  }

  setVolume(vol: number) {
    // The spec's setter throws IndexSizeError outside [0, 1] (jsdom follows
    // suit), so clamp — an out-of-range caller must not escape the sync
    // `void` contract. Non-finite input is an invalid request: ignore it.
    if (!Number.isFinite(vol)) return;
    this.el.volume = Math.min(1, Math.max(0, vol));
  }

  setPlaybackRate(rate: number) {
    // Plain synchronous setter — there is no rate promise to await on an
    // <audio> element (the promise-returning path is the NATIVE setRate).
    // The spec throws NotSupportedError for infinite rates, so clamp to a
    // sane range and catch anything the element still raises: the interface
    // is sync `void`, and a throw would bubble into the player's tick loop.
    if (!Number.isFinite(rate)) return;
    try {
      this.el.playbackRate = Math.min(4, Math.max(0.25, rate));
    } catch (e) {
      console.error('setPlaybackRate failed:', sanitizeErrorMessage(e));
    }
  }

  onTimeUpdate(cb: (time: number) => void): () => void {
    const handler = () => cb(this.el.currentTime);
    this.el.addEventListener('timeupdate', handler);
    return () => this.el.removeEventListener('timeupdate', handler);
  }

  onLoadedMetadata(cb: (duration: number) => void): () => void {
    const handler = () => cb(this.el.duration);
    this.el.addEventListener('loadedmetadata', handler);
    return () => this.el.removeEventListener('loadedmetadata', handler);
  }

  onPlay(cb: () => void): () => void {
    this.el.addEventListener('play', cb);
    return () => this.el.removeEventListener('play', cb);
  }

  onPause(cb: () => void): () => void {
    this.el.addEventListener('pause', cb);
    return () => this.el.removeEventListener('pause', cb);
  }

  onEnded(cb: () => void): () => void {
    this.el.addEventListener('ended', cb);
    return () => this.el.removeEventListener('ended', cb);
  }

  onProgress(cb: (buffered: BufferedRange[]) => void): () => void {
    const handler = () => {
      const ranges: BufferedRange[] = [];
      for (let i = 0; i < this.el.buffered.length; i++) {
        ranges.push({
          start: this.el.buffered.start(i),
          end: this.el.buffered.end(i),
        });
      }
      cb(ranges);
    };
    this.el.addEventListener('progress', handler);
    return () => this.el.removeEventListener('progress', handler);
  }

  onError(cb: (message: string) => void): () => void {
    const handler = () => {
      const err = this.el.error;
      if (err?.code === 4 && this.el.currentSrc) {
        // WebKitGTK reports a stream fetch that never produced bytes (server
        // down, connection refused, timed out) as MEDIA_ERR_SRC_NOT_SUPPORTED
        // — the same code as a genuine decode failure. Ask the network which
        // it was: no answer at all is an outage ("Stream unreachable", which
        // the classifier keeps retryable and holds the queue for); any HTTP
        // answer keeps the honest "unsupported" reading.
        void probeStreamReachability(this.el.currentSrc).then((reachable) =>
          cb(reachable ? `Media error ${err.code}` : 'Stream unreachable'),
        );
        return;
      }
      cb(err ? `Media error ${err.code}` : 'Media error');
    };
    this.el.addEventListener('error', handler);
    return () => this.el.removeEventListener('error', handler);
  }

  onStalled(cb: () => void): () => void {
    this.el.addEventListener('stalled', cb);
    return () => this.el.removeEventListener('stalled', cb);
  }

  get currentTime() {
    return this.el.currentTime;
  }

  get duration() {
    return this.el.duration;
  }

  get paused() {
    return this.el.paused;
  }

  dispose() {
    if (this.audioCtx) {
      void this.audioCtx.close().catch(() => {});
      this.audioCtx = null;
      this.mediaSource = null;
      this.preampNode = null;
      this.eqFilters = [];
    }
  }
}

type AudioEventListener = (...args: unknown[]) => void;

export class NativeAudioController implements AudioController {
  /**
   * `tauri-plugin-native-audio-api` (v1.0.5) exposes NO volume API — verified
   * against `dist-js/index.d.ts` (only initialize/setSource/play/pause/seekTo/
   * setRate/getState/checkpoint/dispose/listener), the crate's permission
   * commands (set_rate but no set_volume), and its Android/iOS sources. The
   * requested value is tracked here for state introspection, but it does not
   * reach the hardware: callers must check `supportsVolume` instead of
   * assuming the ramp did something.
   */
  readonly supportsVolume = false;
  /**
   * The plugin exposes `setRate(rate)` (JS + Android `SetRateArgs` + iOS
   * `setRate`), and {@link NativeAudioController.setPlaybackRate} forwards to
   * it — so the flag is true on every platform this controller runs on,
   * Android included. Android is thus exercised through the same unit path
   * (plugin mock → setRate with the requested value); whether the hardware
   * actually changes speed on a real Android device is env-not-verified here
   * (no emulator/device in CI).
   */
  readonly supportsPlaybackRate = true;

  private _currentTime = 0;
  private _duration = 0;
  private _paused = true;
  private _playing = false;
  private _requestedVolume = 1;
  private _unlisten: (() => void) | null = null;

  private callbacks = new Map<string, Set<AudioEventListener>>();

  /**
   * Single canonical load of the plugin module. Every method funnels through
   * this promise: two concurrent first-time `import()` calls of the same
   * specifier can resolve through different module graphs (a real bug this
   * caught in tests — one caller got the mocked module, the other the real
   * one), and even in production a duplicated load means `initialize()` racing
   * itself. Cached promise ⇒ exactly one import, ever.
   */
  private static _plugin: Promise<typeof import('tauri-plugin-native-audio-api')> | null = null;

  private static loadPlugin() {
    return (this._plugin ??= import('tauri-plugin-native-audio-api'));
  }

  /**
   * Idempotent init: concurrent callers (PlayerStore.init sets playback rate
   * while playTrack starts a source) share ONE initialization promise instead
   * of both passing the `!_initialized` check and double-running initialize().
   */
  private static _init: Promise<void> | null = null;

  private static ensureInitialized() {
    this._init ??= (async () => {
      const { initialize } = await NativeAudioController.loadPlugin();
      await initialize();
    })().catch((e) => {
      // A failed init must not poison the cache — the next play retries.
      this._init = null;
      throw e;
    });
    return this._init;
  }

  private on(event: string, cb: (...args: never[]) => void): () => void {
    if (!this.callbacks.has(event)) this.callbacks.set(event, new Set());
    this.callbacks.get(event)!.add(cb as AudioEventListener);
    return () => this.callbacks.get(event)?.delete(cb as AudioEventListener);
  }

  private emit(event: string, ...args: unknown[]) {
    this.callbacks.get(event)?.forEach((cb) => cb(...(args as never[])));
  }

  async setSrc(url: string) {
    try {
      await NativeAudioController.ensureInitialized();
      const { setSource, addStateListener } = await NativeAudioController.loadPlugin();

      this._unlisten?.();
      this._playing = false;

      await setSource({ src: url, title: '', artist: '' });

      const handle: unknown = await addStateListener(
        (state: { isPlaying: boolean; progress?: number; duration?: number; ended?: boolean }) => {
          if (state.progress !== undefined) {
            this._currentTime = state.progress;
            this.emit('timeupdate', state.progress);
          }
          if (
            state.duration !== undefined &&
            state.duration > 0 &&
            state.duration !== this._duration
          ) {
            this._duration = state.duration;
            this.emit('loadedmetadata', state.duration);
          }
          if (state.ended) this.emit('ended');
          if (state.isPlaying !== this._playing) {
            this._playing = state.isPlaying;
            this._paused = !state.isPlaying;
            this.emit(state.isPlaying ? 'play' : 'pause');
          }
        },
      );
      // Ticket 46 — the plugin's .d.ts declares `Promise<() => void>`, but the
      // installed implementation resolves the `PluginListener` object from
      // `addPluginListener` (`.unregister()`, not callable). Normalize both
      // shapes here so a second `setSrc` unregisters the old listener instead
      // of throwing `TypeError: this._unlisten is not a function`.
      this._unlisten =
        typeof handle === 'function'
          ? (handle as () => void)
          : () => void (handle as { unregister?: () => Promise<unknown> }).unregister?.();
    } catch (e) {
      // A failed setSrc would otherwise dead-end silently (nothing ever plays
      // and no native error event arrives). Route it through `onError` so the
      // player's retry-then-skip path surfaces a toast instead.
      const message = sanitizeErrorMessage(e, 'Could not load audio source');
      console.error('setSrc failed:', message);
      this.emit('error', message);
    }
  }

  /**
   * Ticket 46 — drop the plugin state listener. The player calls this when it
   * swaps backends (768px crossing); without it the discarded controller keeps
   * its handler registered and native state events keep feeding a dead store.
   */
  dispose() {
    this._unlisten?.();
    this._unlisten = null;
  }

  /**
   * Rejects on failure — callers use `.catch(logPlaybackError)`, so the error
   * propagates rather than being swallowed.
   */
  async play() {
    await NativeAudioController.ensureInitialized();
    const { play } = await NativeAudioController.loadPlugin();
    await play();
  }

  /** Never rejects — the interface is sync `void` and callers don't attach handlers. */
  async pause() {
    try {
      const { pause } = await NativeAudioController.loadPlugin();
      await pause();
    } catch (e) {
      console.error('pause failed:', sanitizeErrorMessage(e));
    }
  }

  /** Never rejects — see `pause()`. */
  async seek(time: number) {
    try {
      const { seekTo } = await NativeAudioController.loadPlugin();
      await seekTo(time);
    } catch (e) {
      console.error('seek failed:', sanitizeErrorMessage(e));
    }
  }

  setVolume(vol: number) {
    // No plugin API exists (see supportsVolume) — tracked but NOT applied.
    this._requestedVolume = Math.max(0, Math.min(1, vol));
  }

  /** Fire-and-forget: the interface is sync `void`; failures are logged redacted. */
  setPlaybackRate(rate: number) {
    void (async () => {
      await NativeAudioController.ensureInitialized();
      const { setRate } = await NativeAudioController.loadPlugin();
      await setRate(rate);
    })().catch((e) => {
      console.error('setPlaybackRate failed:', sanitizeErrorMessage(e));
    });
  }

  onTimeUpdate(cb: (time: number) => void) {
    return this.on('timeupdate', cb);
  }
  onLoadedMetadata(cb: (duration: number) => void) {
    return this.on('loadedmetadata', cb);
  }
  onPlay(cb: () => void) {
    return this.on('play', cb);
  }
  onPause(cb: () => void) {
    return this.on('pause', cb);
  }
  onEnded(cb: () => void) {
    return this.on('ended', cb);
  }
  /**
   * The plugin reports no buffered ranges, so this never fires. The returned
   * unsubscriber is still a real (identity) unsubscribe so callers can follow
   * the same cleanup contract; the player's `buffered` state stays empty.
   */
  onProgress(_cb: (buffered: BufferedRange[]) => void) {
    return () => {};
  }
  onError(cb: (message: string) => void) {
    return this.on('error', cb);
  }
  onStalled(cb: () => void) {
    return this.on('stalled', cb);
  }

  get currentTime() {
    return this._currentTime;
  }
  get duration() {
    return this._duration;
  }
  get paused() {
    return this._paused;
  }
  /** Last volume requested via `setVolume` (never applied — see supportsVolume). */
  get volume() {
    return this._requestedVolume;
  }
}

/**
 * The native engine, as the player's controller (slice 19f-d-2).
 *
 * Every decision about audio was made in Rust (ADR-0005): this class is the
 * adapter between the `AudioController` contract and twelve Tauri commands plus
 * four events, and it deliberately adds no DSP of its own.
 *
 * Three things differ from the two controllers above, and each is a place where
 * copying them would have been wrong:
 *
 * - **`supportsVolume` is true and the gain is applied per track**, in the
 *   pipeline, so `appliesReplayGain` is true as well: the player must stop
 *   folding `computeGainFactor` into `setVolume` on this path or a track's gain
 *   lands twice.
 * - **`supportsPlaybackRate` is false** — the engine has no rate control, and the
 *   honest version of one is a pitch-preserving time-stretch rather than a
 *   resample (ticket 57). The interface's contract says the UI must then disable
 *   the control, which is a real, deliberate, user-visible change.
 * - **It joins its own tracks** (`handlesTransitions`), so the player hands it
 *   the next track with `queueNext` instead of warming a second `<audio>`
 *   element: the engine's crossfade has to be the only one.
 *
 * `start()` is public and its rejection is meaningful: a device that cannot be
 * opened is what the app's selection falls back to the HTML controller on.
 */
export class RustAudioController implements AudioController {
  /** The engine applies it at the consumer, so a dragged slider is heard at once. */
  readonly supportsVolume = true;
  /** No rate control yet — see ticket 57, and `supportsPlaybackRate` above. */
  readonly supportsPlaybackRate = false;
  /** ReplayGain is applied in the pipeline; folding it into volume would double it. */
  readonly appliesReplayGain = true;
  /** The engine does its own gapless seam and crossfade. */
  readonly handlesTransitions = true;

  private callbacks = new Map<string, Set<AudioEventListener>>();
  private _currentTime = 0;
  private _duration = 0;
  private _paused = true;
  private _volume = 1;
  private _generation = 0;
  private _state: EnginePlaybackState = 'idle';
  private _underruns = 0;
  private _gain: EngineReplayGain = { ...NO_REPLAY_GAIN };
  /** The one in-flight start, so a second caller joins it instead of racing it. */
  private _starting: Promise<void> | null = null;
  /** The in-flight load, so a `play()` that beat its own `setSrc` waits for it. */
  private _loaded: Promise<void> = Promise.resolve();
  /**
   * The generation the engine's next report will carry *because of a load this
   * controller asked for*, or `null` when there is none to expect.
   *
   * The engine bumps its counter for an explicit load exactly as it does for a
   * seam (`fetch_add` in its `Load` arm), and the reporter — which only sees
   * atomics — cannot tell the two apart. This layer can: the caller asked for
   * this move. Announcing it as a `trackchange` is not a naming quibble, because
   * the player reads that event as "the engine joined a track by itself", moves
   * the queue pointer (`qm.next()` mutates; it is not a peek) and starts a
   * scrobble session for the successor — so over a plain load it shows the *next*
   * track's title in the player bar while the loaded one is what is playing, and
   * pauses outright when the queue has nothing after it. Measured, not reasoned:
   * the desktop e2e pass of 2026-10-17 rendered the successor over the loaded
   * track's own duration until this expectation existed.
   *
   * The value is **expected, not read back**: the counter is `fetch_add(1)` per
   * successful load and nothing else resets it while this controller is bound
   * (that is the same monotonicity `setGeneration` already relies on), so
   * `_generation + 1` is what the load's report will carry. It has to be recorded
   * *before* the command, because the reporter can emit the move in the same
   * 200 ms interval that the load answers in — a value read back afterwards would
   * lose that race and announce the very move this exists to withhold. The one
   * window where the expectation can be wrong is a seam that completed inside
   * that same interval: its move (also `_generation + 1`) is withheld and the
   * load's announced, which costs one early queue step in a moment where the
   * player is loading anyway — the alternative is the failure above on every
   * single load.
   */
  private _ownLoadGeneration: number | null = null;
  private _deviceInfo: AudioDeviceInfo | null = null;
  /** The queued track's decoder facts, emitted when the seam makes it current. */
  private _queuedFormat: EngineTrackPayload | null = null;
  private _unlisten: UnlistenFn[] = [];

  /**
   * Open the output device and start the engine — once.
   *
   * Public because the selection uses it: a machine whose device cannot be
   * opened must fall back to the HTML element rather than sit on a controller
   * that will never make a sound, and this promise rejecting is that signal.
   * A failed start is **not** cached, so the next attempt is a fresh one.
   */
  start(): Promise<void> {
    this._starting ??= this.attach().catch((e) => {
      this._starting = null;
      throw e;
    });
    return this._starting;
  }

  private async attach(): Promise<void> {
    // Subscribe *before* starting: the engine's reporter emits within one
    // interval (200 ms), and a listener installed after the start could miss the
    // first state and lose the fact that audio is already running.
    const unlisten = await Promise.all([
      listen<EngineProgressPayload>(ENGINE_EVENTS.progress, (event) =>
        this.handleProgress(event.payload),
      ),
      listen<EngineStatusPayload>(ENGINE_EVENTS.state, (event) => this.handleState(event.payload)),
      listen<EngineTrackChangePayload>(ENGINE_EVENTS.trackChange, (event) =>
        this.handleTrackChanged(event.payload),
      ),
      listen(ENGINE_EVENTS.ended, () => this.emit('ended')),
    ]);
    try {
      const device = await invoke<AudioDeviceInfo | undefined>(ENGINE_COMMANDS.start);
      if (device && typeof device === 'object') {
        this._deviceInfo = device;
        this.emit('device', device);
        const prefProfile = getBufferProfilePreference();
        if (prefProfile !== 'standard') {
          await this.setBufferProfile(prefProfile).catch(() => {});
        } else {
          const initialStatus = await this.status().catch(() => null);
          if (initialStatus) {
            this.emit('buffer', initialStatus);
          }
        }
      }
    } catch (e) {
      // Leave nothing listening behind a start that failed.
      for (const off of unlisten) off();
      throw e;
    }
    this._unlisten = unlisten;
  }

  /**
   * Load a track. The interface is sync `void`, so the await lives in
   * {@link load} and its failure is routed through `onError` — the element's own
   * `error` event is the analogue, and a rejection nobody catches would be a
   * silent dead end.
   */
  setSrc(url: string) {
    this._loaded = this.load(url);
  }

  private async load(url: string): Promise<void> {
    /** The expectation *this* call armed, so a failure clears only its own. */
    let expected: number | null = null;
    try {
      await this.start();
      // A new source is a new track: the element reports 0/0 the moment `src` is
      // written and the player reads these synchronously, so this path does too.
      this._currentTime = 0;
      this._duration = 0;
      this._paused = true;
      // Armed before the command, because the bump happens *inside* it. A load
      // that fails never reaches the bump, so the expectation goes with it
      // rather than sitting there waiting to swallow the next real boundary.
      expected = this._generation + 1;
      this._ownLoadGeneration = expected;
      const info = await invoke<EngineTrackPayload>(ENGINE_COMMANDS.load, {
        url,
        replayGain: this._gain,
      });
      if (info.device) {
        this._deviceInfo = info.device;
        this.emit('device', info.device);
      }
      this.setDuration(info.durationSeconds);
      this.emit('gain', info.gainDb);
      this._queuedFormat = null;
      this.emit('trackformat', info);
    } catch (e) {
      if (expected !== null && this._ownLoadGeneration === expected) {
        this._ownLoadGeneration = null;
      }
      const message = sanitizeErrorMessage(e, 'Could not load audio source');
      console.error('setSrc failed:', message);
      this.emit('error', message);
    }
  }

  /**
   * Rejects when the engine cannot play — callers use `.catch(logPlaybackError)`,
   * as they do for the native plugin.
   */
  async play() {
    // A `play()` that beat its own `setSrc` must wait for the load: the engine
    // answers "no current track" otherwise, and the caller only sees a pause.
    await this._loaded;
    await invoke(ENGINE_COMMANDS.play);
    this.setPaused(false);
  }

  /** Never rejects — the interface is sync `void` and callers attach no handler. */
  pause() {
    // Optimistic, like the element: the state event confirms within one interval,
    // and a play/pause button that lags 200 ms reads as broken.
    this.setPaused(true);
    void invoke(ENGINE_COMMANDS.pause).catch((e) =>
      console.error('pause failed:', sanitizeErrorMessage(e)),
    );
  }

  /** Never rejects — see `pause()`. Negatives and non-finite values are ignored. */
  seek(time: number) {
    if (!Number.isFinite(time) || time < 0) return;
    this._currentTime = time;
    void invoke(ENGINE_COMMANDS.seek, { seconds: time }).catch((e) =>
      console.error('seek failed:', sanitizeErrorMessage(e)),
    );
  }

  setVolume(vol: number) {
    if (!Number.isFinite(vol)) return;
    const clamped = Math.max(0, Math.min(1, vol));
    this._volume = clamped;
    void invoke(ENGINE_COMMANDS.setVolume, { volume: clamped }).catch((e) =>
      console.error('setVolume failed:', sanitizeErrorMessage(e)),
    );
  }

  /**
   * A deliberate no-op (ticket 57): the engine has no rate control, and the
   * contract is that a controller which does not implement one says so through
   * `supportsPlaybackRate` rather than accepting a value it will ignore.
   */
  setPlaybackRate(_rate: number) {}

  /**
   * Remembered, then sent with the next `load` — the engine takes gain per
   * track, at the moment it opens one, not as a live control. Callers set this
   * from the track they are about to load; a *queued* track carries its own
   * settings into `queueNext`.
   */
  setReplayGain(settings: EngineReplayGain) {
    this._gain = { ...settings };
  }

  setEqBands(gainsDb: number[]) {
    if (!Array.isArray(gainsDb)) return;
    void invoke(ENGINE_COMMANDS.setEqBands, { gainsDb }).catch((e) =>
      console.error('setEqBands failed:', sanitizeErrorMessage(e)),
    );
  }

  /**
   * Queue the next track, and how the two should join.
   *
   * Rejects when the engine refuses (a hard cut is not reachable from here; a
   * fetch or a decode that fails at queue time is), so the caller can decide
   * between falling back to an `ended`-driven advance and reporting the failure.
   */
  async queueNext(
    url: string,
    transition: TransitionName,
    crossfadeSeconds: number,
    replayGain: EngineReplayGain,
  ) {
    await this.start();
    const info = await invoke<EngineTrackPayload>(ENGINE_COMMANDS.queueNext, {
      url,
      replayGain,
      transition,
      crossfadeSeconds,
    });
    // The gain for the track that is *coming*: reported when it is queued, which
    // is also when it was resolved — a crossfade applies it as the fade starts.
    this.emit('gain', info.gainDb);
    // Its decoder facts are announced at the seam, not now: until then the
    // outgoing track is the one playing and the one the readout must describe.
    this._queuedFormat = info;
  }

  async clearNext() {
    this._queuedFormat = null;
    await invoke(ENGINE_COMMANDS.clearNext);
  }

  /** The engine's status, for a caller that prefers a poll to the events. */
  async status(): Promise<EngineStatusPayload> {
    return invoke<EngineStatusPayload>(ENGINE_COMMANDS.status);
  }

  async setBufferProfile(profile: BufferProfileMode): Promise<void> {
    const updated = await invoke<EngineStatusPayload | null>(ENGINE_COMMANDS.setBufferProfile, {
      profile,
    });
    if (updated) {
      this.emit('buffer', updated);
    }
  }

  /**
   * Release the subscriptions and shut the engine down.
   *
   * `dispose` is what the player calls when it swaps backends (the 768px
   * crossing), so the device is given back rather than kept by a controller
   * nothing is listening to. Guarded on `_starting`: a controller that never
   * started must not shut down an engine that belongs to someone else.
   */
  dispose() {
    for (const off of this._unlisten) off();
    this._unlisten = [];
    this.callbacks.clear();
    if (this._starting) {
      void invoke(ENGINE_COMMANDS.shutdown).catch((e) =>
        console.error('audio_engine_shutdown failed:', sanitizeErrorMessage(e)),
      );
    }
    this._starting = null;
  }

  // --------------------------------------------------------------- from the engine

  private handleProgress(payload: EngineProgressPayload) {
    this.setGeneration(payload.trackGeneration);
    this.setDuration(payload.durationSeconds);
    this._currentTime = payload.positionSeconds;
    this.emit('timeupdate', payload.positionSeconds);
  }

  private handleState(payload: EngineStatusPayload) {
    const previous = this._state;
    this._state = payload.state;
    this.setGeneration(payload.trackGeneration);
    this.setDuration(payload.durationSeconds);
    this.emit('buffer', payload);

    // An underrun is the engine's own word for a stall: the producer had no
    // chunk ready when the device asked, so the device played silence. Same
    // meaning as the element's `stalled`, and the player already rate-limits the
    // toast — so the counter the engine keeps becomes something a listener sees
    // rather than a number nobody reads.
    if (payload.underruns > this._underruns) {
      this._underruns = payload.underruns;
      this.emit('stalled');
    }

    if (payload.state === 'playing') {
      this.setPaused(false);
    } else if (payload.state === 'paused') {
      this.setPaused(true);
    } else if (payload.state === 'failed' && previous === 'playing') {
      // Only a failure that arrives *out of playing* is reported here: a load
      // failure already came back as the command's rejection, which carries the
      // structured cause (and the classifier's own bucket). Reporting both would
      // double the retry — the player would skip twice.
      this.emit('error', 'The audio engine stopped playing');
    }
  }

  private handleTrackChanged(payload: EngineTrackChangePayload) {
    this.setGeneration(payload.trackGeneration);
    this.setDuration(payload.durationSeconds);
  }

  /**
   * The generation moved, so a different track is playing. Emitted once per
   * change whichever event carried it first — the progress tick carries the
   * generation too, so without this guard a seam would be announced twice.
   *
   * Only a **forward** move counts. The engine's counter is monotonic (`fetch_add`
   * and nothing else), so a value that did not advance is either a repeat from
   * another event or the reset to 0 that follows a stop — and reporting that as a
   * new track would have the player advance a queue nobody advanced.
   */
  private setGeneration(generation: number) {
    if (!Number.isFinite(generation) || generation <= this._generation) return;
    this._generation = generation;
    if (generation === this._ownLoadGeneration) {
      // The move the load *we* just made caused — see `_ownLoadGeneration`. The
      // caller asked for it, so it is not the boundary this event means: consume
      // the expectation and stay silent. The engine's own seams still announce.
      this._ownLoadGeneration = null;
      return;
    }
    this.emit('trackchange', generation);
    if (this._queuedFormat) {
      this.emit('trackformat', this._queuedFormat);
      this._queuedFormat = null;
    }
  }

  /** Only a positive, changed length is news; a stream declares none, ever. */
  private setDuration(duration: number | null) {
    if (duration == null || !Number.isFinite(duration) || duration <= 0) return;
    if (duration === this._duration) return;
    this._duration = duration;
    this.emit('loadedmetadata', duration);
  }

  private setPaused(paused: boolean) {
    if (this._paused === paused) return;
    this._paused = paused;
    this.emit(paused ? 'pause' : 'play');
  }

  // ------------------------------------------------------------------ the hub

  private on(event: string, cb: (...args: never[]) => void): () => void {
    if (!this.callbacks.has(event)) this.callbacks.set(event, new Set());
    this.callbacks.get(event)!.add(cb as AudioEventListener);
    return () => this.callbacks.get(event)?.delete(cb as AudioEventListener);
  }

  private emit(event: string, ...args: unknown[]) {
    this.callbacks.get(event)?.forEach((cb) => cb(...(args as never[])));
  }

  onTimeUpdate(cb: (time: number) => void) {
    return this.on('timeupdate', cb);
  }
  onLoadedMetadata(cb: (duration: number) => void) {
    return this.on('loadedmetadata', cb);
  }
  onPlay(cb: () => void) {
    return this.on('play', cb);
  }
  onPause(cb: () => void) {
    return this.on('pause', cb);
  }
  onEnded(cb: () => void) {
    return this.on('ended', cb);
  }
  /**
   * The engine reports no byte ranges: its ring is device samples, not a
   * downloaded file. The unsubscriber is a real (identity) one so callers keep
   * the same cleanup contract, and `buffered` stays empty — the same shape as
   * the native controller, for the same reason.
   */
  onProgress(_cb: (buffered: BufferedRange[]) => void) {
    return () => {};
  }
  onError(cb: (message: string) => void) {
    return this.on('error', cb);
  }
  onStalled(cb: () => void) {
    return this.on('stalled', cb);
  }
  onTrackChange(cb: (generation: number) => void) {
    return this.on('trackchange', cb);
  }
  onGainApplied(cb: (gainDb: number) => void) {
    return this.on('gain', cb);
  }
  onDeviceChange(cb: (device: AudioDeviceInfo | null) => void) {
    return this.on('device', cb);
  }
  onTrackFormat(cb: (info: EngineTrackPayload) => void) {
    return this.on('trackformat', cb);
  }
  onBufferTelemetry(cb: (status: EngineStatusPayload) => void) {
    return this.on('buffer', cb);
  }

  get deviceInfo(): AudioDeviceInfo | null {
    return this._deviceInfo;
  }

  get currentTime() {
    return this._currentTime;
  }
  get duration() {
    return this._duration;
  }
  get paused() {
    return this._paused;
  }
  /** Last volume sent to the engine. */
  get volume() {
    return this._volume;
  }
  /** The engine's track counter: moves on every change, asked for or not. */
  get trackGeneration() {
    return this._generation;
  }
}
