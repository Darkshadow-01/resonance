import { describe, it, expect } from 'vitest';
import { shuffle } from '../shuffle';

describe('shuffle', () => {
  const items = ['a', 'b', 'c', 'd', 'e', 'f', 'g', 'h'];

  it('returns every source item exactly once (no drops, no duplicates)', () => {
    for (let run = 0; run < 50; run++) {
      const result = shuffle(items);
      expect(result).toHaveLength(items.length);
      expect([...result].sort()).toEqual([...items].sort());
    }
  });

  it('never mutates the source list', () => {
    const source = [...items];
    shuffle(source);
    expect(source).toEqual(items);
  });

  it('returns a new array instance', () => {
    expect(shuffle(items)).not.toBe(items);
  });

  it('is deterministic under an injected RNG', () => {
    // Constant 0 → every swap targets index 0, a fixed permutation.
    const alwaysZero = () => 0;
    expect(shuffle(items, alwaysZero)).toEqual(shuffle(items, alwaysZero));

    // A scripted sequence reproduces one exact permutation.
    const script = [0.99, 0.99, 0.99, 0.99, 0.99, 0.99, 0.99];
    let i = 0;
    const next = () => script[i++ % script.length]!;
    expect(shuffle(items, next)).toEqual(items); // j === i → identity

    // Max-value RNG always swaps with itself → identity as well.
    expect(shuffle(items, () => 0.9999999)).toEqual(items);
  });

  it('can produce a non-identity order (the shuffle actually shuffles)', () => {
    const result = shuffle(items, () => 0);
    expect(result).not.toEqual(items);
  });

  it('handles empty and single-item lists', () => {
    expect(shuffle([])).toEqual([]);
    expect(shuffle(['only'])).toEqual(['only']);
  });
});
