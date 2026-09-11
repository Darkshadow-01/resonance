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

export class NativeAudioController implements AudioController {
  private _currentTime = 0;
  private _duration = 0;
  private _paused = true;
  private _initialized = false;
  private _playing = false;
  private _endedCallback: (() => void) | null = null;
  private _unlisten: (() => void) | null = null;

  private timeUpdateCbs: ((time: number) => void)[] = [];
  private loadedMetadataCbs: ((duration: number) => void)[] = [];
  private playCbs: (() => void)[] = [];
  private pauseCbs: (() => void)[] = [];

  private static async ensureInitialized() {
    if (!this._initialized) {
      const { initialize } = await import('tauri-plugin-native-audio-api');
      await initialize();
      this._initialized = true;
    }
  }

  private static _initialized = false;

  async setSrc(url: string) {
    await NativeAudioController.ensureInitialized();
    const { setSource, addStateListener } = await import('tauri-plugin-native-audio-api');

    this._unlisten?.();
    this._playing = false;

    await setSource({
      src: url,
      title: '',
      artist: '',
    });

    this._unlisten = await addStateListener(
      (state: { isPlaying: boolean; progress?: number; duration?: number; ended?: boolean }) => {
        if (state.progress !== undefined) {
          this._currentTime = state.progress;
          for (const cb of this.timeUpdateCbs) cb(state.progress);
        }
        if (
          state.duration !== undefined &&
          state.duration > 0 &&
          state.duration !== this._duration
        ) {
          this._duration = state.duration;
          for (const cb of this.loadedMetadataCbs) cb(state.duration);
        }
        if (state.ended && this._endedCallback) {
          this._endedCallback();
        }
        if (state.isPlaying !== this._playing) {
          this._playing = state.isPlaying;
          this._paused = !state.isPlaying;
          for (const cb of state.isPlaying ? this.playCbs : this.pauseCbs) cb();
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

  // No-op: tauri-plugin-native-audio does not expose a volume API.
  // Volume on mobile is controlled via OS hardware buttons.
  setVolume(_vol: number) {}

  // No-op: tauri-plugin-native-audio does not expose a playback rate API.
  setPlaybackRate(_rate: number) {}

  onTimeUpdate(cb: (time: number) => void): () => void {
    this.timeUpdateCbs.push(cb);
    return () => {
      this.timeUpdateCbs = this.timeUpdateCbs.filter((c) => c !== cb);
    };
  }

  onLoadedMetadata(cb: (duration: number) => void): () => void {
    this.loadedMetadataCbs.push(cb);
    return () => {
      this.loadedMetadataCbs = this.loadedMetadataCbs.filter((c) => c !== cb);
    };
  }

  onPlay(cb: () => void): () => void {
    this.playCbs.push(cb);
    return () => {
      this.playCbs = this.playCbs.filter((c) => c !== cb);
    };
  }

  onPause(cb: () => void): () => void {
    this.pauseCbs.push(cb);
    return () => {
      this.pauseCbs = this.pauseCbs.filter((c) => c !== cb);
    };
  }

  onEnded(cb: () => void): () => void {
    this._endedCallback = cb;
    return () => {
      this._endedCallback = null;
    };
  }

  onProgress(_cb: (buffered: BufferedRange[]) => void): () => void {
    return () => {};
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
