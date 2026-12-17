import { read, write } from './storage';

const PREF_RECENT_SEARCHES = 'resonance.recent_searches';
const LEGACY_RECENT_SEARCHES = 'aurora.recent_searches';
const MAX_RECENT = 8;

function migrateLegacyRecentSearches(): void {
  if (read(PREF_RECENT_SEARCHES, (raw) => raw, null) !== null) return;
  const legacy = read(LEGACY_RECENT_SEARCHES, (raw) => raw, null);
  if (legacy === null) return;
  write(PREF_RECENT_SEARCHES, legacy);
  write(LEGACY_RECENT_SEARCHES, null);
}

function parseSearches(raw: string): string[] {
  const parsed: unknown = JSON.parse(raw);
  if (!Array.isArray(parsed)) return [];
  return parsed.filter((x): x is string => typeof x === 'string' && x.trim().length > 0);
}

export function getRecentSearches(): string[] {
  migrateLegacyRecentSearches();
  return read(PREF_RECENT_SEARCHES, parseSearches, []);
}

export function addRecentSearch(query: string): string[] {
  const q = query.trim();
  if (!q) return getRecentSearches();
  const next = [q, ...getRecentSearches().filter((s) => s !== q)].slice(0, MAX_RECENT);
  return write(PREF_RECENT_SEARCHES, JSON.stringify(next)) ? next : getRecentSearches();
}

export function clearRecentSearches(): void {
  write(PREF_RECENT_SEARCHES, null);
  write(LEGACY_RECENT_SEARCHES, null);
}

export function removeRecentSearch(query: string): string[] {
  const next = getRecentSearches().filter((s) => s !== query);
  write(PREF_RECENT_SEARCHES, JSON.stringify(next));
  return next;
}
