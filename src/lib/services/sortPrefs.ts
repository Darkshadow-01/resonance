import type { SortChoice, SortDirection } from './sort';

/**
 * localStorage persistence for per-surface sort + filter choices (P1-4).
 *
 * Follows the `prefs.ts` pattern: `resonance.*` keys, guarded
 * `typeof localStorage === 'undefined'` reads (SSR/tests), and validation on
 * read so a stale or corrupt value can never break a page — anything unknown
 * falls back to the surface's default.
 *
 * Storage format: one flat string per surface — `"<key>:<dir>"` for sorts
 * (keys are fixed identifiers, never user text) and the raw value for
 * filters (may contain any character, so it is stored verbatim, not parsed).
 */

const SORT_PREFIX = 'resonance.sort.';
const FILTER_PREFIX = 'resonance.filter.';

function readRaw(prefix: string, surface: string): string | null {
  if (typeof localStorage === 'undefined') return null;
  return localStorage.getItem(prefix + surface);
}

/**
 * The persisted sort for `surface`, clamped to `allowedKeys` when given.
 * Invalid JSON-ish values, unknown directions and unknown keys (e.g. an option
 * removed from a newer build) all fall back to `fallback`.
 */
export function getSortChoice(
  surface: string,
  fallback: SortChoice,
  allowedKeys?: readonly string[],
): SortChoice {
  const raw = readRaw(SORT_PREFIX, surface);
  if (raw === null) return { ...fallback };
  const sep = raw.lastIndexOf(':');
  if (sep <= 0) return { ...fallback };
  const key = raw.slice(0, sep);
  const dir = raw.slice(sep + 1);
  if (dir !== 'asc' && dir !== 'desc') return { ...fallback };
  if (allowedKeys && !allowedKeys.includes(key)) return { ...fallback };
  return { key, dir: dir as SortDirection };
}

export function setSortChoice(surface: string, choice: SortChoice): void {
  if (typeof localStorage === 'undefined') return;
  localStorage.setItem(SORT_PREFIX + surface, `${choice.key}:${choice.dir}`);
}

/**
 * The persisted filter value for `surface` (empty string = "All").
 * Returned as-is — no key vocabulary, so no parsing, no silent drops.
 */
export function getFilterValue(surface: string, fallback = ''): string {
  const raw = readRaw(FILTER_PREFIX, surface);
  return raw === null ? fallback : raw;
}

export function setFilterValue(surface: string, value: string): void {
  if (typeof localStorage === 'undefined') return;
  if (value === '') {
    localStorage.removeItem(FILTER_PREFIX + surface);
    return;
  }
  localStorage.setItem(FILTER_PREFIX + surface, value);
}
