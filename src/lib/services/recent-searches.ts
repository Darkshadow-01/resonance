const PREF_RECENT_SEARCHES = 'aurora.recent_searches';
const MAX_RECENT = 8;

export function getRecentSearches(): string[] {
  if (typeof localStorage === 'undefined') return [];
  try {
    const raw = localStorage.getItem(PREF_RECENT_SEARCHES);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter((x): x is string => typeof x === 'string' && x.trim().length > 0);
  } catch {
    return [];
  }
}

export function addRecentSearch(query: string): string[] {
  const q = query.trim();
  if (typeof localStorage === 'undefined' || !q) return getRecentSearches();
  const next = [q, ...getRecentSearches().filter((s) => s !== q)].slice(0, MAX_RECENT);
  localStorage.setItem(PREF_RECENT_SEARCHES, JSON.stringify(next));
  return next;
}

export function clearRecentSearches(): void {
  if (typeof localStorage === 'undefined') return;
  localStorage.removeItem(PREF_RECENT_SEARCHES);
}

export function removeRecentSearch(query: string): string[] {
  if (typeof localStorage === 'undefined') return [];
  const next = getRecentSearches().filter((s) => s !== query);
  localStorage.setItem(PREF_RECENT_SEARCHES, JSON.stringify(next));
  return next;
}
