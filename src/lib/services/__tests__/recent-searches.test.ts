import { describe, it, expect, beforeEach, vi } from 'vitest';

const store: Record<string, string> = {};

vi.stubGlobal('localStorage', {
  getItem: (key: string) => store[key] ?? null,
  setItem: (key: string, value: string) => {
    store[key] = value;
  },
  removeItem: (key: string) => {
    delete store[key];
  },
  clear: () => {
    for (const k of Object.keys(store)) delete store[k];
  },
});

import { getRecentSearches, addRecentSearch, clearRecentSearches } from '../recent-searches';

describe('recent searches', () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it('returns empty when key absent', () => {
    expect(getRecentSearches()).toEqual([]);
  });

  it('adds query to front', () => {
    addRecentSearch('radiohead');
    expect(getRecentSearches()).toEqual(['radiohead']);
  });

  it('dedupes and moves to front', () => {
    addRecentSearch('radiohead');
    addRecentSearch('bjork');
    addRecentSearch('radiohead');
    expect(getRecentSearches()).toEqual(['radiohead', 'bjork']);
  });

  it('ignores blank query', () => {
    addRecentSearch('   ');
    expect(getRecentSearches()).toEqual([]);
  });

  it('caps at 8 entries', () => {
    for (let i = 0; i < 12; i++) addRecentSearch(`q${i}`);
    expect(getRecentSearches()).toHaveLength(8);
    expect(getRecentSearches()[0]).toBe('q11');
  });

  it('clears list', () => {
    addRecentSearch('x');
    clearRecentSearches();
    expect(getRecentSearches()).toEqual([]);
  });

  it('survives corrupt JSON', () => {
    localStorage.setItem('resonance.recent_searches', '{not json');
    expect(getRecentSearches()).toEqual([]);
  });

  it('migrates legacy aurora key on read', () => {
    localStorage.setItem('aurora.recent_searches', JSON.stringify(['old']));
    expect(getRecentSearches()).toEqual(['old']);
    expect(localStorage.getItem('resonance.recent_searches')).toBe(JSON.stringify(['old']));
    expect(localStorage.getItem('aurora.recent_searches')).toBeNull();
  });
});
