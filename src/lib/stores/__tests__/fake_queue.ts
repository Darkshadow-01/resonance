import type { QueueApi } from '$lib/stores/queue_client';
import type { QueueOutcome, QueuedTrack, QueueSnapshot, RepeatMode } from '$lib/services/queue';

/**
 * A stand-in for the shell's queue commands.
 *
 * **The rules live in Rust** — in `resonance-core`'s `queue.rs`, proved by
 * forty-three tests there and by the shell's own commands in
 * `src-tauri/tests/live_queue.rs`. This double exists for one reason: the
 * player's tests need *a* queue to drive, and vitest cannot call Rust.
 *
 * So it is a double, not a second implementation: it is as small as it can
 * be while still answering the player's questions, and it is deliberately
 * kept in step with the core's documented behaviour. The end-to-end suite
 * (`tests/e2e/`) drives the **real** shell, so the wiring between the webview
 * and the core's queue is proved there, not here.
 */
export class FakeQueueApi implements QueueApi {
  private tracks: QueuedTrack[] = [];
  private original: QueuedTrack[] = [];
  private index: number | null = null;
  private shuffled = false;
  private repeat: RepeatMode = 'off';

  /** Every command this double was asked for, in order. */
  calls: string[] = [];

  /** Forget everything — a fresh queue between tests. */
  reset() {
    this.tracks = [];
    this.original = [];
    this.index = null;
    this.shuffled = false;
    this.repeat = 'off';
    this.calls = [];
  }

  async state(): Promise<QueueSnapshot> {
    this.calls.push('state');
    return this.snapshot();
  }

  async playTrack(track: QueuedTrack, tracks: QueuedTrack[]): Promise<QueueOutcome> {
    this.calls.push('playTrack');
    this.original = [...tracks];
    this.tracks = this.shuffled ? this.shuffled_(tracks) : [...tracks];
    this.index = this.tracks.findIndex((t) => t.id === track.id);
    if (this.index === -1 && this.tracks.length > 0) this.index = 0;
    if (this.index === -1) this.index = null;
    return this.stayed();
  }

  async next(): Promise<QueueOutcome> {
    this.calls.push('next');
    const moved = this.advance();
    return { snapshot: this.snapshot(), moved_to: moved };
  }

  async previous(): Promise<QueueOutcome> {
    this.calls.push('previous');
    const moved = this.retreat();
    return { snapshot: this.snapshot(), moved_to: moved };
  }

  async toggleShuffle(): Promise<QueueOutcome> {
    this.calls.push('toggleShuffle');
    this.shuffled = !this.shuffled;
    if (this.shuffled) {
      const current = this.currentTrack();
      const rest = this.original.filter((t) => t.id !== current?.id);
      const shuffled = this.shuffled_(rest);
      this.tracks = current ? [current, ...shuffled] : shuffled;
      this.index = current ? 0 : null;
    } else {
      const current = this.currentTrack();
      this.tracks = [...this.original];
      this.index = current ? this.tracks.findIndex((t) => t.id === current.id) : null;
      if (this.index === -1) this.index = null;
    }
    return this.stayed();
  }

  async toggleRepeat(): Promise<QueueOutcome> {
    this.calls.push('toggleRepeat');
    this.repeat = this.repeat === 'off' ? 'all' : this.repeat === 'all' ? 'one' : 'off';
    return this.stayed();
  }

  async remove(index: number): Promise<QueueOutcome> {
    this.calls.push('remove');
    if (index < 0 || index >= this.tracks.length) return this.stayed();
    const current = this.index;
    const [removed] = this.tracks.splice(index, 1);
    this.original = this.original.filter((t) => t.id !== removed?.id);
    if (current !== null) {
      if (index < current) this.index = current - 1;
      else if (index === current && current >= this.tracks.length) {
        this.index = this.tracks.length - 1;
      }
    }
    return this.stayed();
  }

  async add(track: QueuedTrack): Promise<QueueOutcome> {
    this.calls.push('add');
    this.tracks.push(track);
    this.original.push(track);
    return this.stayed();
  }

  async jumpTo(index: number): Promise<QueueOutcome> {
    this.calls.push('jumpTo');
    let moved: QueuedTrack | null = null;
    if (index >= 0 && index < this.tracks.length) {
      this.index = index;
      moved = this.tracks[index] ?? null;
    }
    return { snapshot: this.snapshot(), moved_to: moved };
  }

  async move(from: number, to: number): Promise<QueueOutcome> {
    this.calls.push('move');
    if (from === to || from < 0 || from >= this.tracks.length) return this.stayed();
    if (to < 0 || to >= this.tracks.length) return this.stayed();
    const current = this.index;
    const [track] = this.tracks.splice(from, 1);
    if (track) this.tracks.splice(to, 0, track);
    if (current !== null) {
      if (current === from) this.index = to;
      else if (from < current && to >= current) this.index = current - 1;
      else if (from > current && to <= current) this.index = current + 1;
    }
    this.original = [...this.tracks];
    return this.stayed();
  }

  async clear(): Promise<QueueOutcome> {
    this.calls.push('clear');
    this.tracks = [];
    this.original = [];
    this.index = null;
    return this.stayed();
  }

  async restore(
    tracks: QueuedTrack[],
    index: number,
    shuffle: boolean,
    repeat: RepeatMode,
  ): Promise<QueueOutcome> {
    this.calls.push('restore');
    this.tracks = [...tracks];
    this.original = [...tracks];
    this.index = tracks.length === 0 ? null : Math.min(Math.max(index, 0), tracks.length - 1);
    this.shuffled = shuffle;
    this.repeat = repeat;
    return this.stayed();
  }

  /** The track the cursor is on. */
  currentTrack(): QueuedTrack | null {
    if (this.index === null) return null;
    return this.tracks[this.index] ?? null;
  }

  /** The track that would play next, without moving the cursor. */
  peekNext(): QueuedTrack | null {
    if (this.tracks.length === 0) return null;
    if (this.repeat === 'one') return this.currentTrack();
    if (this.index !== null && this.index < this.tracks.length - 1) {
      return this.tracks[this.index + 1] ?? null;
    }
    if (this.repeat === 'all') return this.tracks[0] ?? null;
    return null;
  }

  private advance(): QueuedTrack | null {
    if (this.tracks.length === 0) return null;
    if (this.repeat === 'one') return this.currentTrack();
    if (this.index !== null && this.index < this.tracks.length - 1) {
      this.index += 1;
      return this.currentTrack();
    }
    if (this.repeat === 'all') {
      this.index = 0;
      return this.currentTrack();
    }
    return null;
  }

  private retreat(): QueuedTrack | null {
    if (this.tracks.length === 0) return null;
    if (this.index !== null && this.index > 0) this.index -= 1;
    return this.currentTrack();
  }

  private snapshot(): QueueSnapshot {
    return {
      queue: [...this.tracks],
      current_index: this.index,
      current_track: this.currentTrack(),
      peek_next: this.peekNext(),
      shuffle: this.shuffled,
      repeat: this.repeat,
    };
  }

  private stayed(): QueueOutcome {
    return { snapshot: this.snapshot(), moved_to: null };
  }

  /** Fisher-Yates, walking backwards — the core's shuffle. */
  private shuffled_(items: QueuedTrack[]): QueuedTrack[] {
    const out = [...items];
    for (let i = out.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      const temp = out[i]!;
      out[i] = out[j]!;
      out[j] = temp;
    }
    return out;
  }
}
