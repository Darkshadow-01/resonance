/**
 * The queue's rules, for the browser and e2e shell stand-ins.
 *
 * Import-free by design: the e2e shim serialises `createDemoQueue.toString()`
 * into a classic script, so this function may not reference module scope.
 * Keep it to plain functions, interfaces and type aliases — no enums,
 * namespaces or parameter properties, whose output is not standalone.
 *
 * The rules mirror `resonance-core`'s `core/src/queue.rs`; the conformance
 * fixture in `test-vectors/queue-conformance.json` is the shared contract.
 */

/** What happens at the end of the queue. */
export type RepeatMode = 'off' | 'all' | 'one';

/** One track in the queue. No stream URL: the shell's queue never carries one. */
export interface QueueTrack {
  id: string;
  title: string;
  artist: string;
  duration: number;
  cover_art: string | null;
  starred: string | null;
}

/** The queue as a shell renders it. */
export interface QueueSnapshot {
  queue: QueueTrack[];
  current_index: number | null;
  current_track: QueueTrack | null;
  peek_next: QueueTrack | null;
  shuffle: boolean;
  repeat: RepeatMode;
}

/** What an operation did. `moved_to` is the track the cursor moved to. */
export interface QueueOutcome {
  snapshot: QueueSnapshot;
  moved_to: QueueTrack | null;
}

/** The value the shims hold. */
export interface DemoQueue {
  snapshot(): QueueSnapshot;
  playTrack(track: QueueTrack | null | undefined, tracks: QueueTrack[]): QueueOutcome;
  next(): QueueOutcome;
  previous(): QueueOutcome;
  toggleShuffle(): QueueOutcome;
  toggleRepeat(): QueueOutcome;
  remove(index: number): QueueOutcome;
  add(track: QueueTrack): QueueOutcome;
  jumpTo(index: number): QueueOutcome;
  move(from: number, to: number): QueueOutcome;
  clear(): QueueOutcome;
  restore(tracks: QueueTrack[], index: number, shuffle: boolean, repeat: RepeatMode): QueueOutcome;
}

export function createDemoQueue(initial: {
  tracks: QueueTrack[];
  index: number | null;
  shuffle: boolean;
  repeat: RepeatMode;
}): DemoQueue {
  let tracks = initial.tracks.slice();
  let original = initial.tracks.slice();
  let index: number | null =
    tracks.length === 0 ? null : Math.min(Math.max(initial.index ?? 0, 0), tracks.length - 1);
  let shuffle = initial.shuffle;
  let repeat = initial.repeat;

  function currentIndex(): number | null {
    if (index === null || index < 0 || index >= tracks.length) return null;
    return index;
  }

  function currentTrack(): QueueTrack | null {
    const at = currentIndex();
    return at === null ? null : tracks[at]!;
  }

  function peekNext(): QueueTrack | null {
    if (tracks.length === 0) return null;
    if (repeat === 'one') return currentTrack();
    const at = currentIndex();
    if (at !== null && at < tracks.length - 1) return tracks[at + 1]!;
    if (repeat === 'all') return tracks[0]!;
    return null;
  }

  function snapshot(): QueueSnapshot {
    return {
      queue: tracks.slice(),
      current_index: currentIndex(),
      current_track: currentTrack(),
      peek_next: peekNext(),
      shuffle,
      repeat,
    };
  }

  function stayed(): QueueOutcome {
    return { snapshot: snapshot(), moved_to: null };
  }

  function shuffled(input: QueueTrack[]): QueueTrack[] {
    const next = input.slice();
    for (let i = next.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      const swap = next[i]!;
      next[i] = next[j]!;
      next[j] = swap;
    }
    return next;
  }

  function playTrack(track: QueueTrack | null | undefined, queue: QueueTrack[]): QueueOutcome {
    original = queue.slice();
    tracks = shuffle ? shuffled(queue) : queue.slice();
    const at = tracks.findIndex((candidate) => candidate.id === track?.id);
    index = tracks.length === 0 ? null : at === -1 ? 0 : at;
    return stayed();
  }

  function nextTrack(): QueueTrack | null {
    if (tracks.length === 0) return null;
    if (repeat === 'one') return currentTrack();
    const at = currentIndex();
    if (at !== null && at < tracks.length - 1) {
      index = at + 1;
      return currentTrack();
    }
    if (repeat === 'all') {
      index = 0;
      return currentTrack();
    }
    return null;
  }

  function previousTrack(): QueueTrack | null {
    if (tracks.length === 0) return null;
    const at = currentIndex();
    if (at !== null && at > 0) index = at - 1;
    return currentTrack();
  }

  function next(): QueueOutcome {
    const moved = nextTrack();
    return { snapshot: snapshot(), moved_to: moved };
  }

  function previous(): QueueOutcome {
    const moved = previousTrack();
    return { snapshot: snapshot(), moved_to: moved };
  }

  function toggleShuffle(): QueueOutcome {
    shuffle = !shuffle;
    if (shuffle) {
      const current = currentTrack();
      const rest = original.filter((track) => track.id !== current?.id);
      const shuffledRest = shuffled(rest);
      index = current === null ? null : 0;
      if (current !== null) shuffledRest.unshift(current);
      tracks = shuffledRest;
    } else {
      // The playing track is read before the order is restored: it is the
      // track under the cursor in the shuffled queue.
      const current = currentTrack();
      tracks = original.slice();
      if (current !== null) {
        const at = tracks.findIndex((candidate) => candidate.id === current.id);
        index = at === -1 ? null : at;
      }
    }
    return stayed();
  }

  function toggleRepeat(): QueueOutcome {
    repeat = repeat === 'off' ? 'all' : repeat === 'all' ? 'one' : 'off';
    return stayed();
  }

  function remove(at: number): QueueOutcome {
    if (at < 0 || at >= tracks.length) return stayed();
    // The cursor is read raw, before the splice: a bounds-checked read can
    // fall off the end of the shorter queue and skip the adjustment.
    const raw = index;
    const removed = tracks.splice(at, 1)[0]!;
    original = original.filter((track) => track.id !== removed.id);
    if (raw !== null) {
      if (at < raw) index = raw - 1;
      else if (at === raw && raw >= tracks.length) {
        // Mirrors Rust's `len().saturating_sub(1)`: an emptied queue keeps
        // raw 0 (reported as no cursor) rather than the null sentinel.
        index = Math.max(0, tracks.length - 1);
      }
    }
    return stayed();
  }

  function add(track: QueueTrack): QueueOutcome {
    tracks.push(track);
    original.push(track);
    return stayed();
  }

  function jumpTo(at: number): QueueOutcome {
    if (at < 0 || at >= tracks.length) return stayed();
    index = at;
    return { snapshot: snapshot(), moved_to: tracks[at]! };
  }

  function move(from: number, to: number): QueueOutcome {
    if (from === to || from < 0 || from >= tracks.length || to < 0 || to >= tracks.length) {
      return stayed();
    }
    const current = currentIndex();
    const track = tracks.splice(from, 1)[0]!;
    tracks.splice(to, 0, track);
    if (current !== null) {
      if (current === from) index = to;
      else if (from < current && to >= current) index = current - 1;
      else if (from > current && to <= current) index = current + 1;
    }
    original = tracks.slice();
    return stayed();
  }

  function clear(): QueueOutcome {
    tracks = [];
    original = [];
    index = null;
    return stayed();
  }

  function restore(
    nextTracks: QueueTrack[],
    nextIndex: number,
    nextShuffle: boolean,
    nextRepeat: RepeatMode,
  ): QueueOutcome {
    tracks = nextTracks.slice();
    original = nextTracks.slice();
    index = tracks.length === 0 ? null : Math.min(Math.max(nextIndex, 0), tracks.length - 1);
    shuffle = nextShuffle;
    repeat = nextRepeat;
    return stayed();
  }

  return {
    snapshot,
    playTrack,
    next,
    previous,
    toggleShuffle,
    toggleRepeat,
    remove,
    add,
    jumpTo,
    move,
    clear,
    restore,
  };
}
