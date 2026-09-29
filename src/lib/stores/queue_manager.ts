export type RepeatMode = 'off' | 'all' | 'one';

export interface QueuedTrack {
  id: string;
  url: string;
  title: string;
  artist: string;
  duration: number;
  cover_art: string | null;
  starred: string | null;
  track_gain?: number | null;
  album_gain?: number | null;
  track_peak?: number | null;
  album_peak?: number | null;
}

export class QueueManager {
  queue: QueuedTrack[] = [];
  currentIndex: number = -1;
  shuffle: boolean = false;
  repeat: RepeatMode = 'off';

  private originalQueue: QueuedTrack[] = [];
  private _onChange: (() => void) | null = null;

  onChange(cb: () => void) {
    this._onChange = cb;
  }

  private notifyChange() {
    this._onChange?.();
  }

  get currentTrack(): QueuedTrack | null {
    if (this.currentIndex >= 0 && this.currentIndex < this.queue.length) {
      return this.queue[this.currentIndex]!;
    }
    return null;
  }

  playTrack(track: QueuedTrack, queue: QueuedTrack[] = []) {
    this.originalQueue = [...queue];
    this.queue = this.shuffle ? this.shuffleArray([...queue]) : [...queue];
    this.currentIndex = this.queue.findIndex((t) => t.id === track.id);
    if (this.currentIndex === -1 && this.queue.length > 0) {
      this.currentIndex = 0;
    }
    this.notifyChange();
  }

  next(): QueuedTrack | null {
    if (this.queue.length === 0) return null;

    if (this.repeat === 'one') {
      return this.currentTrack;
    }

    if (this.currentIndex !== -1 && this.currentIndex < this.queue.length - 1) {
      this.currentIndex++;
      return this.currentTrack;
    }

    if (this.repeat === 'all' && this.queue.length > 0) {
      this.currentIndex = 0;
      return this.currentTrack;
    }

    return null;
  }

  prev(): QueuedTrack | null {
    if (this.queue.length === 0) return null;
    if (this.currentIndex > 0) {
      this.currentIndex--;
      return this.currentTrack;
    }
    return this.currentTrack;
  }

  toggleShuffle(): void {
    this.shuffle = !this.shuffle;
    if (this.shuffle) {
      const current = this.currentTrack;
      const rest = this.originalQueue.filter((t) => t.id !== current?.id);
      const shuffled = this.shuffleArray(rest);
      this.queue = current ? [current, ...shuffled] : shuffled;
      this.currentIndex = current ? 0 : -1;
    } else {
      const current = this.currentTrack;
      this.queue = [...this.originalQueue];
      if (current) {
        this.currentIndex = this.queue.findIndex((t) => t.id === current.id);
      }
    }
    this.notifyChange();
  }

  toggleRepeat(): void {
    if (this.repeat === 'off') this.repeat = 'all';
    else if (this.repeat === 'all') this.repeat = 'one';
    else this.repeat = 'off';
    this.notifyChange();
  }

  removeFromQueue(index: number): void {
    if (index < 0 || index >= this.queue.length) return;

    const removed = this.queue[index]!;
    this.queue.splice(index, 1);
    this.originalQueue = this.originalQueue.filter((t) => t.id !== removed.id);

    if (index < this.currentIndex) {
      this.currentIndex--;
    } else if (index === this.currentIndex) {
      if (this.currentIndex >= this.queue.length) {
        this.currentIndex = this.queue.length - 1;
      }
    }
    this.notifyChange();
  }

  addToQueue(track: QueuedTrack): void {
    this.queue.push(track);
    this.originalQueue.push(track);
    this.notifyChange();
  }

  jumpTo(index: number): QueuedTrack | null {
    if (index < 0 || index >= this.queue.length) return null;
    this.currentIndex = index;
    this.notifyChange();
    return this.currentTrack;
  }

  clear(): void {
    this.queue = [];
    this.originalQueue = [];
    this.currentIndex = -1;
    this.notifyChange();
  }

  /** Load a persisted queue. Seeds originalQueue so shuffle-off cannot wipe it. */
  restore(tracks: QueuedTrack[], index: number, shuffle: boolean, repeat: RepeatMode): void {
    this.queue = [...tracks];
    this.originalQueue = [...tracks];
    this.currentIndex = tracks.length === 0 ? -1 : Math.min(Math.max(index, 0), tracks.length - 1);
    this.shuffle = shuffle;
    this.repeat = repeat;
    this.notifyChange();
  }

  moveTrack(fromIndex: number, toIndex: number): void {
    if (fromIndex === toIndex) return;
    if (fromIndex < 0 || fromIndex >= this.queue.length) return;
    if (toIndex < 0 || toIndex >= this.queue.length) return;

    const track = this.queue[fromIndex]!;
    const isCurrentTrack = this.currentIndex === fromIndex;

    this.queue.splice(fromIndex, 1);
    this.queue.splice(toIndex, 0, track);

    if (isCurrentTrack) {
      this.currentIndex = toIndex;
    } else if (fromIndex < this.currentIndex && toIndex >= this.currentIndex) {
      this.currentIndex--;
    } else if (fromIndex > this.currentIndex && toIndex <= this.currentIndex) {
      this.currentIndex++;
    }

    this.originalQueue = [...this.queue];
    this.notifyChange();
  }

  private shuffleArray(arr: QueuedTrack[]): QueuedTrack[] {
    const a = [...arr];
    for (let i = a.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      const temp = a[i]!;
      a[i] = a[j]!;
      a[j] = temp;
    }
    return a;
  }
}
