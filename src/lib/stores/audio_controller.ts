export interface AudioController {
  setSrc(url: string): void;
  play(): Promise<void>;
  pause(): void;
  seek(time: number): void;
  setVolume(vol: number): void;

  onTimeUpdate(cb: (time: number) => void): () => void;
  onLoadedMetadata(cb: (duration: number) => void): () => void;
  onPlay(cb: () => void): () => void;
  onPause(cb: () => void): () => void;
  onEnded(cb: () => void): () => void;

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
