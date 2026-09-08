export type RepeatMode = 'off' | 'all' | 'one';

export interface QueuedTrack {
  id: string;
  url: string;
  title: string;
  artist: string;
  duration: number;
  cover_art: string | null;
  starred: string | null;
}

export class QueueManager {
  queue: QueuedTrack[] = [];
  currentIndex: number = -1;
  shuffle: boolean = false;
  repeat: RepeatMode = 'off';

  private originalQueue: QueuedTrack[] = [];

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
  }

  toggleRepeat(): void {
    if (this.repeat === 'off') this.repeat = 'all';
    else if (this.repeat === 'all') this.repeat = 'one';
    else this.repeat = 'off';
  }

  addToQueue(track: QueuedTrack): void {
    this.originalQueue.push(track);
    if (this.shuffle) {
      this.queue.push(track);
    } else {
      if (this.currentIndex === -1) {
        this.currentIndex = this.queue.length;
      }
      this.queue.push(track);
    }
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
  }

  reorderQueue(from: number, to: number): void {
    if (from < 0 || from >= this.queue.length || to < 0 || to >= this.queue.length) return;

    const [item] = this.queue.splice(from, 1);
    this.queue.splice(to, 0, item!);

    if (this.currentIndex === from) {
      this.currentIndex = to;
    } else if (from < this.currentIndex && to >= this.currentIndex) {
      this.currentIndex--;
    } else if (from > this.currentIndex && to <= this.currentIndex) {
      this.currentIndex++;
    }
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
