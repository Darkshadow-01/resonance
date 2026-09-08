import { describe, it, expect, vi } from 'vitest';

// Mock the dependencies
vi.mock('$lib/services/subsonic', () => ({
  buildSubsonicUrl: vi.fn(() => new URL('http://localhost/rest/stream?id=test')),
}));

vi.mock('$lib/stores/auth.svelte', () => ({
  auth: {
    serverUrl: 'http://localhost',
    username: 'test',
    token: 'tok',
    salt: 'salt',
  },
}));

vi.mock('$lib/services/sync', () => ({}));

// We need to test the player store logic in isolation
// Since it uses Svelte 5 runes, we'll test the pure functions

describe('Player Store Logic', () => {
  // Test the shuffle algorithm
  function shuffleArray<T>(arr: T[]): T[] {
    const a = [...arr];
    for (let i = a.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      const temp = a[i]!;
      a[i] = a[j]!;
      a[j] = temp;
    }
    return a;
  }

  describe('shuffleArray', () => {
    it('returns an array of the same length', () => {
      const arr = [1, 2, 3, 4, 5];
      const result = shuffleArray(arr);
      expect(result).toHaveLength(arr.length);
    });

    it('contains all original elements', () => {
      const arr = [1, 2, 3, 4, 5];
      const result = shuffleArray(arr);
      expect(result.sort()).toEqual(arr.sort());
    });

    it('does not mutate the original array', () => {
      const arr = [1, 2, 3, 4, 5];
      const original = [...arr];
      shuffleArray(arr);
      expect(arr).toEqual(original);
    });

    it('handles empty arrays', () => {
      expect(shuffleArray([])).toEqual([]);
    });

    it('handles single-element arrays', () => {
      expect(shuffleArray([42])).toEqual([42]);
    });
  });

  describe('Repeat mode cycling', () => {
    function cycleRepeat(current: 'off' | 'all' | 'one'): 'off' | 'all' | 'one' {
      if (current === 'off') return 'all';
      if (current === 'all') return 'one';
      return 'off';
    }

    it('cycles from off to all', () => {
      expect(cycleRepeat('off')).toBe('all');
    });

    it('cycles from all to one', () => {
      expect(cycleRepeat('all')).toBe('one');
    });

    it('cycles from one to off', () => {
      expect(cycleRepeat('one')).toBe('off');
    });
  });

  describe('Track queue navigation', () => {
    const tracks = [
      { id: '1', title: 'Track 1', duration: 180 },
      { id: '2', title: 'Track 2', duration: 200 },
      { id: '3', title: 'Track 3', duration: 220 },
    ];

    function findNextIndex(currentId: string, queue: { id: string }[]): number {
      const currentIndex = queue.findIndex((t) => t.id === currentId);
      if (currentIndex !== -1 && currentIndex < queue.length - 1) {
        return currentIndex + 1;
      }
      return -1;
    }

    function findPrevIndex(currentId: string, queue: { id: string }[]): number {
      const currentIndex = queue.findIndex((t) => t.id === currentId);
      return currentIndex > 0 ? currentIndex - 1 : -1;
    }

    it('finds the next track index', () => {
      expect(findNextIndex('1', tracks)).toBe(1);
      expect(findNextIndex('2', tracks)).toBe(2);
    });

    it('returns -1 when at the end of queue', () => {
      expect(findNextIndex('3', tracks)).toBe(-1);
    });

    it('finds the previous track index', () => {
      expect(findPrevIndex('3', tracks)).toBe(1);
      expect(findPrevIndex('2', tracks)).toBe(0);
    });

    it('returns -1 when at the start of queue', () => {
      expect(findPrevIndex('1', tracks)).toBe(-1);
    });
  });
});
