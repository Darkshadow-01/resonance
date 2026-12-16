import { describe, it, expect, beforeEach, vi } from 'vitest';

const store: Record<string, string> = {};
vi.stubGlobal('localStorage', {
  getItem: (k: string) => store[k] ?? null,
  setItem: (k: string, v: string) => {
    store[k] = v;
  },
  removeItem: (k: string) => {
    delete store[k];
  },
  clear: () => {
    for (const k of Object.keys(store)) delete store[k];
  },
  key: (i: number) => Object.keys(store)[i] ?? null,
  get length() {
    return Object.keys(store).length;
  },
});

import {
  saveSmartFilter,
  loadSmartFilters,
  deleteSmartFilter,
  describeSmartFilter,
  toSmartFilterQuery,
} from '../smartFilters';

describe('smartFilters', () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it('persists and deletes saved smart filter rules', () => {
    const saved = saveSmartFilter({
      name: '2020s Ambient',
      genre: 'Ambient',
      minYear: 2020,
      maxYear: null,
      favoritesOnly: true,
      downloadedOnly: false,
      losslessOnly: true,
      limit: 25,
    });
    expect(saved).toHaveLength(1);
    expect(loadSmartFilters()[0]?.name).toBe('2020s Ambient');
    expect(loadSmartFilters()[0]?.losslessOnly).toBe(true);

    const afterDelete = deleteSmartFilter(saved[0]!.id);
    expect(afterDelete).toHaveLength(0);
    expect(loadSmartFilters()).toEqual([]);
  });

  it('describes rules concisely for UI display including Lossless', () => {
    expect(
      describeSmartFilter({
        id: 'sf1',
        name: 'Faves',
        genre: 'Ambient',
        minYear: 2010,
        maxYear: 2020,
        favoritesOnly: true,
        downloadedOnly: true,
        losslessOnly: true,
        limit: 50,
      }),
    ).toBe('Ambient · 2010–2020 · Favorites · Downloaded · Lossless');
  });

  it('serializes a SmartFilterRule into a SQL query payload', () => {
    expect(
      toSmartFilterQuery({
        id: 'sf1',
        name: 'Hi-Res',
        genre: '  Jazz ',
        minYear: 1990,
        maxYear: null,
        favoritesOnly: false,
        downloadedOnly: true,
        losslessOnly: true,
        limit: 40,
      }),
    ).toEqual({
      genre: 'Jazz',
      minYear: 1990,
      maxYear: null,
      favoritesOnly: false,
      downloadedOnly: true,
      losslessOnly: true,
      limit: 40,
    });
  });
});
