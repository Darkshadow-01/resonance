import { sanitizeErrorMessage } from '../utils/redact';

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
}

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

export class HtmlAudioController implements AudioController {
  private el: HTMLAudioElement;

  /** The element exposes both controls natively. */
  readonly supportsVolume = true;
  readonly supportsPlaybackRate = true;

  constructor(el: HTMLAudioElement) {
    this.el = el;
  }

  setSrc(url: string) {
    this.el.src = url;
  }

  async play() {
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
