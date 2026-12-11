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

import type { TrackRow } from '../types';
import {
  saveSmartFilter,
  loadSmartFilters,
  deleteSmartFilter,
  evaluateSmartFilter,
  describeSmartFilter,
  toSmartFilterQuery,
} from '../smartFilters';

function makeTrack(overrides: Partial<TrackRow>): TrackRow {
  return {
    id: 't1',
    title: 'Track',
    album: 'Album',
    artist: 'Artist',
    track: 1,
    year: 2022,
    genre: 'Electronic',
    cover_art: null,
    size: 1000,
    duration: 200,
    bit_rate: 960,
    path: '/music/track.flac',
    album_id: 'a1',
    artist_id: 'ar1',
    starred: null,
    ...overrides,
  };
}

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

  it('evaluates genre, year bounds, favorites-only, downloaded-only, and lossless-only rules accurately', () => {
    const tracks: TrackRow[] = [
      makeTrack({
        id: 't1',
        genre: 'Electronic',
        year: 2021,
        starred: '2024-01-01',
        path: '/music/t1.flac',
      }),
      makeTrack({ id: 't2', genre: 'Jazz', year: 1998, starred: null, path: '/music/t2.flac' }),
      makeTrack({
        id: 't3',
        genre: 'Electronic',
        year: 2022,
        starred: '2024-01-05',
        path: '/music/t3.mp3',
        bit_rate: 320,
      }),
      makeTrack({
        id: 't4',
        genre: 'Electronic',
        year: 2024,
        starred: '2024-02-01',
        path: '/music/t4.flac',
      }),
    ];

    const matched = evaluateSmartFilter(
      {
        id: 'sf1',
        name: 'Recent Electronic Lossless Favorites',
        genre: 'electronic',
        minYear: 2020,
        maxYear: 2025,
        favoritesOnly: true,
        downloadedOnly: true,
        losslessOnly: true,
        limit: 50,
      },
      {
        tracks,
        downloadedIds: new Set(['t1', 't3']),
      },
    );

    expect(matched.map((t) => t.id)).toEqual(['t1']);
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
