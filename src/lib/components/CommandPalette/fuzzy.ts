/**
 * Tiny fuzzy matcher for the command palette — no dependency, no regex
 * escaping, deterministic ranking.
 *
 * Matching is case-insensitive subsequence matching with positional bonuses:
 * start-of-string, start-of-word, consecutive runs and word completion all
 * score higher than a scattered mid-word hit. A multi-word query is split on
 * whitespace and *every* term must match (title or a keyword) — scores are
 * summed.
 */

const BASE = 1;
const START_OF_STRING = 12;
const START_OF_WORD = 10;
const CONSECUTIVE = 6;
const WORD_END = 8;
/** Keywords match weaker than the title so title hits always outrank them. */
const KEYWORD_PENALTY = 12;
/** Nudge shorter targets up when scores tie (applied once per target). */
const LENGTH_PENALTY = 0.01;

function isSeparator(ch: string | undefined): boolean {
  return ch !== undefined && /[\s\-_/.:()&[\]]/.test(ch);
}

/**
 * Score one term against one target. Higher is better; `null` = no match.
 * Exported for tests; palette code uses {@link rankCommands}.
 */
export function fuzzyScore(term: string, target: string): number | null {
  if (!term) return 0;
  const q = term.toLowerCase();
  const t = target.toLowerCase();
  if (q.length > t.length) return null;

  // best[j] = score of matching q[0..i] with q[i] landing exactly at t[j].
  let prev: (number | null)[] = new Array(t.length).fill(null);

  for (let i = 0; i < q.length; i++) {
    const curr: (number | null)[] = new Array(t.length).fill(null);
    // Running max of prev[j'] for j' < j — the best non-consecutive path.
    let bestBefore: number | null = null;
    const isLastQueryChar = i === q.length - 1;

    for (let j = 0; j < t.length; j++) {
      // `?? null`: with `noUncheckedIndexedAccess` an array read is
      // `number | null | undefined`, and `!== null` alone would not narrow it.
      const consecutive = j > 0 ? (prev[j - 1] ?? null) : null;
      if (t[j] === q[i]) {
        let score: number | null = null;
        if (i === 0) {
          if (j === 0) score = START_OF_STRING + BASE;
          else if (isSeparator(t[j - 1])) score = START_OF_WORD + BASE;
          else score = BASE;
        } else if (consecutive !== null) {
          score = consecutive + CONSECUTIVE + BASE;
        } else if (bestBefore !== null) {
          score = bestBefore + BASE;
        }
        if (score !== null && isLastQueryChar) {
          if (j === t.length - 1 || isSeparator(t[j + 1])) score += WORD_END;
        }
        curr[j] = score;
      }
      if (prev[j] !== null) {
        bestBefore = bestBefore === null ? prev[j]! : Math.max(bestBefore, prev[j]!);
      }
    }

    if (curr.every((v) => v === null)) return null; // term cannot match
    prev = curr;
  }

  let best = -Infinity;
  for (const v of prev) if (v !== null && v > best) best = v;
  if (best === -Infinity) return null;
  return best - t.length * LENGTH_PENALTY;
}

export interface RankableCommand {
  id: string;
  title: string;
  keywords?: string[];
}

export interface RankedCommand<T extends RankableCommand> {
  command: T;
  score: number;
}

/** Score one term (or multi-word phrase) against a command's title + keywords. */
export function scoreCommand(query: string, command: RankableCommand): number | null {
  const terms = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  if (terms.length === 0) return 0;

  let total = 0;
  for (const term of terms) {
    const titleScore = fuzzyScore(term, command.title);
    let best = titleScore;
    for (const kw of command.keywords ?? []) {
      const kwScore = fuzzyScore(term, kw);
      if (kwScore !== null) {
        const penalized = kwScore - KEYWORD_PENALTY;
        if (best === null || penalized > best) best = penalized;
      }
    }
    if (best === null) return null; // every term must match somewhere
    total += best;
  }
  return total;
}

/**
 * Rank commands against a query. An empty/whitespace query returns every
 * command in declaration order (score 0). Ties keep declaration order —
 * `Array.prototype.sort` is stable.
 */
export function rankCommands<T extends RankableCommand>(
  query: string,
  commands: readonly T[],
): Array<RankedCommand<T>> {
  if (!query.trim()) return commands.map((command) => ({ command, score: 0 }));

  const ranked: Array<RankedCommand<T>> = [];
  for (const command of commands) {
    const score = scoreCommand(query, command);
    if (score !== null) ranked.push({ command, score });
  }
  ranked.sort((a, b) => b.score - a.score);
  return ranked;
}
