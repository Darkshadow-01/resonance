import { describe, expect, it } from 'vitest';
import fixture from '../../../../test-vectors/queue-conformance.json';
import { createDemoQueue, type QueueTrack, type RepeatMode } from '../demoQueue';

type Op =
  | { op: 'play_track'; track: string; queue: string[] }
  | { op: 'next' }
  | { op: 'previous' }
  | { op: 'toggle_shuffle' }
  | { op: 'toggle_repeat' }
  | { op: 'remove'; index: number }
  | { op: 'add'; track: string }
  | { op: 'jump_to'; index: number }
  | { op: 'move'; from: number; to: number }
  | { op: 'clear' }
  | { op: 'restore'; tracks: string[]; index: number; shuffle: boolean; repeat: RepeatMode };

interface Case {
  description: string;
  initial: {
    tracks: string[];
    index: number | null;
    shuffle: boolean;
    repeat: RepeatMode;
  };
  ops: Op[];
  expected?: {
    ids: string[];
    current_index: number | null;
    current_id: string | null;
    peek_id: string | null;
    shuffle: boolean;
    repeat: RepeatMode;
  };
  expected_invariants?: {
    ids_sorted: string[];
    current_id: string | null;
    shuffle: boolean;
    repeat: RepeatMode;
  };
}

const catalog = fixture.tracks as Record<string, QueueTrack>;

function track(id: string): QueueTrack {
  const found = catalog[id];
  if (!found) throw new Error(`unknown fixture track ${id}`);
  return found;
}

function tracks(ids: string[]): QueueTrack[] {
  return ids.map(track);
}

describe('demoQueue conformance', () => {
  for (const testCase of fixture.cases as Case[]) {
    it(testCase.description, () => {
      const queue = createDemoQueue({
        tracks: tracks(testCase.initial.tracks),
        index: testCase.initial.index,
        shuffle: testCase.initial.shuffle,
        repeat: testCase.initial.repeat,
      });

      for (const op of testCase.ops) {
        switch (op.op) {
          case 'play_track':
            queue.playTrack(track(op.track), tracks(op.queue));
            break;
          case 'next':
            queue.next();
            break;
          case 'previous':
            queue.previous();
            break;
          case 'toggle_shuffle':
            queue.toggleShuffle();
            break;
          case 'toggle_repeat':
            queue.toggleRepeat();
            break;
          case 'remove':
            queue.remove(op.index);
            break;
          case 'add':
            queue.add(track(op.track));
            break;
          case 'jump_to':
            queue.jumpTo(op.index);
            break;
          case 'move':
            queue.move(op.from, op.to);
            break;
          case 'clear':
            queue.clear();
            break;
          case 'restore':
            queue.restore(tracks(op.tracks), op.index, op.shuffle, op.repeat);
            break;
        }
      }

      const snapshot = queue.snapshot();
      const ids = snapshot.queue.map((t) => t.id);
      const currentId = snapshot.current_track?.id ?? null;
      const peekId = snapshot.peek_next?.id ?? null;

      if (testCase.expected) {
        expect(ids).toEqual(testCase.expected.ids);
        expect(snapshot.current_index).toBe(testCase.expected.current_index);
        expect(currentId).toBe(testCase.expected.current_id);
        expect(peekId).toBe(testCase.expected.peek_id);
        expect(snapshot.shuffle).toBe(testCase.expected.shuffle);
        expect(snapshot.repeat).toBe(testCase.expected.repeat);
      } else if (testCase.expected_invariants) {
        expect([...ids].sort()).toEqual(testCase.expected_invariants.ids_sorted);
        expect(currentId).toBe(testCase.expected_invariants.current_id);
        expect(snapshot.shuffle).toBe(testCase.expected_invariants.shuffle);
        expect(snapshot.repeat).toBe(testCase.expected_invariants.repeat);
      } else {
        throw new Error(`${testCase.description}: no expectation`);
      }
    });
  }
});
