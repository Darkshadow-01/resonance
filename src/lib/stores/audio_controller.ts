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

  onTimeUpdate(cb: (time: number) => void): () => void;
  onLoadedMetadata(cb: (duration: number) => void): () => void;
  onPlay(cb: () => void): () => void;
  onPause(cb: () => void): () => void;
  onEnded(cb: () => void): () => void;
  onProgress(cb: (buffered: BufferedRange[]) => void): () => void;
  onError(cb: (message: string) => void): () => void;
  onStalled(cb: () => void): () => void;

  readonly currentTime: number;
  readonly duration: number;
  readonly paused: boolean;
}

export class HtmlAudioController implements AudioController {
  private el: HTMLAudioElement;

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
    this.el.volume = vol;
  }

  setPlaybackRate(rate: number) {
    this.el.playbackRate = rate;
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
  private _currentTime = 0;
  private _duration = 0;
  private _paused = true;
  private _initialized = false;
  private _playing = false;
  private _endedCallback: (() => void) | null = null;
  private _unlisten: (() => void) | null = null;

  private callbacks = new Map<string, Set<AudioEventListener>>();

  private static async ensureInitialized() {
    if (!this._initialized) {
      const { initialize } = await import('tauri-plugin-native-audio-api');
      await initialize();
      this._initialized = true;
    }
  }

  private static _initialized = false;

  private on(event: string, cb: (...args: never[]) => void): () => void {
    if (!this.callbacks.has(event)) this.callbacks.set(event, new Set());
    this.callbacks.get(event)!.add(cb as AudioEventListener);
    return () => this.callbacks.get(event)?.delete(cb as AudioEventListener);
  }

  private emit(event: string, ...args: unknown[]) {
    this.callbacks.get(event)?.forEach((cb) => cb(...(args as never[])));
  }

  async setSrc(url: string) {
    await NativeAudioController.ensureInitialized();
    const { setSource, addStateListener } = await import('tauri-plugin-native-audio-api');

    this._unlisten?.();
    this._playing = false;

    await setSource({ src: url, title: '', artist: '' });

    this._unlisten = await addStateListener(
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
  }

  async play() {
    const { play } = await import('tauri-plugin-native-audio-api');
    await play();
  }

  async pause() {
    const { pause } = await import('tauri-plugin-native-audio-api');
    await pause();
  }

  async seek(time: number) {
    const { seekTo } = await import('tauri-plugin-native-audio-api');
    await seekTo(time);
  }

  setVolume(_vol: number) {}
  setPlaybackRate(_rate: number) {}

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
    this._endedCallback = cb;
    return this.on('ended', cb);
  }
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
}
