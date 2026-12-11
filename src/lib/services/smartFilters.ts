import { parseTrackAudioFormat } from './audioQuality';
import type { SmartFilterQuery, TrackRow } from './types';

export interface SmartFilterRule {
  id: string;
  name: string;
  genre: string;
  minYear: number | null;
  maxYear: number | null;
  favoritesOnly: boolean;
  downloadedOnly: boolean;
  losslessOnly: boolean;
  limit: number;
}

const STORAGE_KEY = 'resonance.smart_filters';

function hasStorage(): boolean {
  return typeof localStorage !== 'undefined';
}

export function normalizeSmartFilterRule(
  input: Partial<SmartFilterRule> & { name: string },
): SmartFilterRule {
  const minYear =
    typeof input.minYear === 'number' && Number.isFinite(input.minYear)
      ? Math.round(input.minYear)
      : null;
  const maxYear =
    typeof input.maxYear === 'number' && Number.isFinite(input.maxYear)
      ? Math.round(input.maxYear)
      : null;
  const rawLimit =
    typeof input.limit === 'number' && Number.isFinite(input.limit) ? Math.round(input.limit) : 50;
  return {
    id:
      input.id && input.id.trim().length > 0
        ? input.id.trim()
        : `sf-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`,
    name: input.name.trim(),
    genre: typeof input.genre === 'string' ? input.genre.trim() : '',
    minYear,
    maxYear,
    favoritesOnly: Boolean(input.favoritesOnly),
    downloadedOnly: Boolean(input.downloadedOnly),
    losslessOnly: Boolean(input.losslessOnly),
    limit: Math.max(1, Math.min(200, rawLimit)),
  };
}

export function toSmartFilterQuery(rule: SmartFilterRule): SmartFilterQuery {
  return {
    genre: rule.genre.trim() || null,
    minYear: rule.minYear,
    maxYear: rule.maxYear,
    favoritesOnly: rule.favoritesOnly,
    downloadedOnly: rule.downloadedOnly,
    losslessOnly: rule.losslessOnly,
    limit: rule.limit,
  };
}

export function loadSmartFilters(): SmartFilterRule[] {
  if (!hasStorage()) return [];
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw) as unknown;
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter(
        (item): item is SmartFilterRule =>
          Boolean(item) &&
          typeof item === 'object' &&
          typeof (item as SmartFilterRule).name === 'string' &&
          (item as SmartFilterRule).name.trim().length > 0,
      )
      .map((item) => normalizeSmartFilterRule(item));
  } catch {
    return [];
  }
}

export function persistSmartFilters(rules: SmartFilterRule[]): void {
  if (!hasStorage()) return;
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(rules));
  } catch {
    // Ignore storage quota errors
  }
}

export function saveSmartFilter(
  input: Partial<SmartFilterRule> & { name: string },
): SmartFilterRule[] {
  const normalized = normalizeSmartFilterRule(input);
  const current = loadSmartFilters();
  const existingIdx = current.findIndex((r) => r.id === normalized.id);
  const next =
    existingIdx >= 0
      ? current.map((r, i) => (i === existingIdx ? normalized : r))
      : [normalized, ...current];
  persistSmartFilters(next);
  return next;
}

export function deleteSmartFilter(id: string): SmartFilterRule[] {
  const next = loadSmartFilters().filter((r) => r.id !== id);
  persistSmartFilters(next);
  return next;
}

export function evaluateSmartFilter(
  rule: SmartFilterRule,
  context: {
    tracks: TrackRow[];
    downloadedIds?: ReadonlySet<string>;
    starredIds?: ReadonlySet<string>;
  },
): TrackRow[] {
  const genreNeedle = rule.genre.trim().toLowerCase();
  const downloaded = context.downloadedIds ?? new Set<string>();
  const starred = context.starredIds ?? new Set<string>();

  const matched = context.tracks.filter((track) => {
    if (genreNeedle) {
      const trackGenre = (track.genre ?? '').toLowerCase();
      if (!trackGenre.includes(genreNeedle)) return false;
    }
    if (rule.minYear !== null) {
      if (typeof track.year !== 'number' || track.year < rule.minYear) return false;
    }
    if (rule.maxYear !== null) {
      if (typeof track.year !== 'number' || track.year > rule.maxYear) return false;
    }
    if (rule.favoritesOnly) {
      if (!track.starred && !starred.has(track.id)) return false;
    }
    if (rule.downloadedOnly) {
      if (!downloaded.has(track.id)) return false;
    }
    if (rule.losslessOnly) {
      if (!parseTrackAudioFormat(track).isLossless) return false;
    }
    return true;
  });

  return matched.slice(0, rule.limit);
}

export function describeSmartFilter(rule: SmartFilterRule): string {
  const parts: string[] = [];
  if (rule.genre) parts.push(rule.genre);
  if (rule.minYear !== null && rule.maxYear !== null) {
    parts.push(`${rule.minYear}–${rule.maxYear}`);
  } else if (rule.minYear !== null) {
    parts.push(`${rule.minYear}+`);
  } else if (rule.maxYear !== null) {
    parts.push(`≤${rule.maxYear}`);
  }
  if (rule.favoritesOnly) parts.push('Favorites');
  if (rule.downloadedOnly) parts.push('Downloaded');
  if (rule.losslessOnly) parts.push('Lossless');
  return parts.length > 0 ? parts.join(' · ') : 'All synced tracks';
}
