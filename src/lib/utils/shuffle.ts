/**
 * Fisher–Yates shuffle (backward variant) — the same algorithm
 * `QueueManager.shuffleArray` runs for the play queue.
 *
 * Returns a new array; the input is never mutated. `rng` is injectable so
 * tests can pin the permutation without asserting a particular random order.
 */
export function shuffle<T>(items: readonly T[], rng: () => number = Math.random): T[] {
  const result = [...items];
  for (let i = result.length - 1; i > 0; i--) {
    const j = Math.floor(rng() * (i + 1));
    const swap = result[i]!;
    result[i] = result[j]!;
    result[j] = swap;
  }
  return result;
}
