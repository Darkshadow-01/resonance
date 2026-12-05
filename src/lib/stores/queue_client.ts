import * as queueApi from '$lib/services/queue';
import type { QueueOutcome, QueuedTrack, QueueSnapshot, RepeatMode } from '$lib/services/queue';

/**
 * The webview's handle on the queue.
 *
 * The rules live in the core; the Tauri shell holds the value; this is the
 * client that asks. Every operation answers with the queue's **snapshot**, and
 * this class keeps it — so the webview renders the core's state and never
 * keeps a second copy of the rules (ADR-0011).
 *
 * The operations are asynchronous because they are a round trip to the shell.
 * The reads are not: the snapshot is applied when the answer arrives, so a
 * read after an operation sees that operation's result.
 */

/** The commands this client makes. The seam the tests replace. */
export interface QueueApi {
  state(): Promise<QueueSnapshot>;
  playTrack(track: QueuedTrack, tracks: QueuedTrack[]): Promise<QueueOutcome>;
  next(): Promise<QueueOutcome>;
  previous(): Promise<QueueOutcome>;
  toggleShuffle(): Promise<QueueOutcome>;
  toggleRepeat(): Promise<QueueOutcome>;
  remove(index: number): Promise<QueueOutcome>;
  add(track: QueuedTrack): Promise<QueueOutcome>;
  jumpTo(index: number): Promise<QueueOutcome>;
  move(from: number, to: number): Promise<QueueOutcome>;
  clear(): Promise<QueueOutcome>;
  restore(
    tracks: QueuedTrack[],
    index: number,
    shuffle: boolean,
    repeat: RepeatMode,
  ): Promise<QueueOutcome>;
}

/** The client the app uses: the shell's commands over IPC. */
const shellApi: QueueApi = {
  state: () => queueApi.queueState(),
  playTrack: (track, tracks) => queueApi.queuePlayTrack(track, tracks),
  next: () => queueApi.queueNext(),
  previous: () => queueApi.queuePrevious(),
  toggleShuffle: () => queueApi.queueToggleShuffle(),
  toggleRepeat: () => queueApi.queueToggleRepeat(),
  remove: (index) => queueApi.queueRemove(index),
  add: (track) => queueApi.queueAdd(track),
  jumpTo: (index) => queueApi.queueJumpTo(index),
  move: (from, to) => queueApi.queueMove(from, to),
  clear: () => queueApi.queueClear(),
  restore: (tracks, index, shuffle, repeat) =>
    queueApi.queueRestore(tracks, index, shuffle, repeat),
};

export class QueueClient {
  /** The playing order — shuffled when shuffle is on. */
  queue: QueuedTrack[] = [];
  /** Where the cursor is; `null` means nothing is playing. */
  currentIndex: number | null = null;
  /** The track under the cursor. */
  currentTrack: QueuedTrack | null = null;
  /** The track that would play next, without moving the cursor. */
  peekNext: QueuedTrack | null = null;
  /** Whether the queue plays in a shuffled order. */
  shuffle = false;
  /** What happens at the end of the queue. */
  repeat: RepeatMode = 'off';

  private readonly api: QueueApi;
  private change: (() => void) | null = null;
  /**
   * How many answers have been applied.
   *
   * The operations are round trips, so two of them can be in flight at once:
   * the state read at start-up, say, and a play the user asked for while it
   * was still coming back. The count tells a late answer from a late one.
   */
  private applied = 0;

  constructor(api: QueueApi = shellApi) {
    this.api = api;
  }

  /** Register the callback that fires when the queue changes. */
  onChange(cb: () => void) {
    this.change = cb;
  }

  /**
   * Take the queue as it is now — used at start-up.
   *
   * A read that comes back after an operation has already been applied is
   * dropped: it is older, and applying it would put the queue back.
   */
  async load(): Promise<void> {
    const before = this.applied;
    const snapshot = await this.api.state();
    if (this.applied !== before) return;
    this.apply({ snapshot, moved_to: null });
  }

  /** Play a track, with `tracks` as the playing order. */
  async playTrack(track: QueuedTrack, tracks: QueuedTrack[]): Promise<void> {
    this.apply(await this.api.playTrack(track, tracks));
  }

  /** Advance the cursor. The answer is the track it moved to, if it moved. */
  async next(): Promise<QueuedTrack | null> {
    const outcome = await this.api.next();
    this.apply(outcome);
    return outcome.moved_to;
  }

  /** Move the cursor back. The answer is the track it moved to. */
  async previous(): Promise<QueuedTrack | null> {
    const outcome = await this.api.previous();
    this.apply(outcome);
    return outcome.moved_to;
  }

  /** Turn shuffle on or off. */
  async toggleShuffle(): Promise<void> {
    this.apply(await this.api.toggleShuffle());
  }

  /** Cycle repeat: off → all → one → off. */
  async toggleRepeat(): Promise<void> {
    this.apply(await this.api.toggleRepeat());
  }

  /** Remove the track at `index`. */
  async remove(index: number): Promise<void> {
    this.apply(await this.api.remove(index));
  }

  /** Add a track to the end. */
  async add(track: QueuedTrack): Promise<void> {
    this.apply(await this.api.add(track));
  }

  /** Move the cursor to `index`. The answer is the track it moved to. */
  async jumpTo(index: number): Promise<QueuedTrack | null> {
    const outcome = await this.api.jumpTo(index);
    this.apply(outcome);
    return outcome.moved_to;
  }

  /** Move a track from one place in the queue to another. */
  async move(from: number, to: number): Promise<void> {
    this.apply(await this.api.move(from, to));
  }

  /** Empty the queue. */
  async clear(): Promise<void> {
    this.apply(await this.api.clear());
  }

  /** Adopt a persisted queue. */
  async restore(
    tracks: QueuedTrack[],
    index: number,
    shuffle: boolean,
    repeat: RepeatMode,
  ): Promise<void> {
    this.apply(await this.api.restore(tracks, index, shuffle, repeat));
  }

  /** Take the answer, and tell whoever is listening that it changed. */
  private apply(outcome: QueueOutcome) {
    this.applied += 1;
    const { snapshot } = outcome;
    this.queue = snapshot.queue ?? [];
    this.currentIndex = snapshot.current_index ?? null;
    this.currentTrack = snapshot.current_track ?? null;
    this.peekNext = snapshot.peek_next ?? null;
    this.shuffle = snapshot.shuffle ?? false;
    this.repeat = snapshot.repeat ?? 'off';
    this.change?.();
  }
}
