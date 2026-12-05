import { describe, it, expect } from 'vitest';
import { readFileSync } from 'node:fs';
import {
  sortRows,
  isKnownSortKey,
  defaultDirForKey,
  albumComparator,
  artistComparator,
  trackComparator,
  playlistComparator,
  genreChipComparator,
  yearChipComparator,
  downloadComparator,
  ALBUM_SORT_OPTIONS,
  ALBUM_SORT_DEFAULT,
  ARTIST_ALBUMS_SORT_DEFAULT,
  STARRED_ALBUM_SORT_OPTIONS,
  STARRED_ALBUM_SORT_DEFAULT,
  ARTIST_SORT_OPTIONS,
  ARTIST_SORT_DEFAULT,
  STARRED_ARTIST_SORT_DEFAULT,
  STARRED_ARTIST_SORT_OPTIONS,
  TRACK_SORT_DEFAULT,
  TRACK_SORT_OPTIONS,
  PLAYLIST_SORT_OPTIONS,
  PLAYLIST_SORT_DEFAULT,
  GENRE_CHIP_SORT_OPTIONS,
  GENRE_CHIP_SORT_DEFAULT,
  YEAR_CHIP_SORT_OPTIONS,
  YEAR_CHIP_SORT_DEFAULT,
  DOWNLOAD_SORT_OPTIONS,
  DOWNLOAD_SORT_DEFAULT,
  type SortChoice,
} from '../sort';
import type { AlbumRow, ArtistRow, TrackRow, PlaylistRow } from '../types';

function album(overrides: Partial<AlbumRow> = {}): AlbumRow {
  return {
    id: 'a1',
    name: 'Album',
    artist: 'Artist',
    artist_id: 'ar1',
    song_count: 10,
    duration: 1000,
    created: '2024-01-01T00:00:00Z',
    cover_art: null,
    year: null,
    genre: null,
    starred: null,
    ...overrides,
  };
}

function artist(overrides: Partial<ArtistRow> = {}): ArtistRow {
  return {
    id: 'ar1',
    name: 'Artist',
    album_count: 1,
    cover_art: null,
    starred: null,
    ...overrides,
  };
}

function track(overrides: Partial<TrackRow> = {}): TrackRow {
  return {
    id: 't1',
    title: 'Track',
    album: 'Album',
    artist: 'Artist',
    track: null,
    year: null,
    genre: null,
    cover_art: null,
    size: null,
    duration: 100,
    bit_rate: null,
    path: null,
    album_id: null,
    artist_id: null,
    starred: null,
    ...overrides,
  };
}

function playlist(overrides: Partial<PlaylistRow> = {}): PlaylistRow {
  return {
    id: 'p1',
    name: 'Playlist',
    comment: null,
    owner: null,
    song_count: null,
    duration: null,
    created: null,
    cover_art: null,
    ...overrides,
  };
}

describe('sortRows', () => {
  it('returns a new array and leaves the source untouched', () => {
    const src = [3, 1, 2];
    const out = sortRows(src, (a, b) => a - b);
    expect(out).toEqual([1, 2, 3]);
    expect(src).toEqual([3, 1, 2]);
    expect(out).not.toBe(src);
  });

  it('null compare returns an order-preserving copy', () => {
    const src = ['b', 'a'];
    const out = sortRows(src, null);
    expect(out).toEqual(['b', 'a']);
    expect(out).not.toBe(src);
  });

  it('is stable for equal keys', () => {
    const rows = [
      { id: 1, k: 'same' },
      { id: 2, k: 'same' },
      { id: 3, k: 'same' },
    ];
    expect(sortRows(rows, (a, b) => a.k.localeCompare(b.k)).map((r) => r.id)).toEqual([1, 2, 3]);
  });
});

describe('isKnownSortKey', () => {
  it('accepts keys present in the option list and rejects stale ones', () => {
    expect(isKnownSortKey('title', ALBUM_SORT_OPTIONS)).toBe(true);
    expect(isKnownSortKey('play-count', ALBUM_SORT_OPTIONS)).toBe(false);
    expect(isKnownSortKey('', ALBUM_SORT_OPTIONS)).toBe(false);
  });
});

describe('albumComparator', () => {
  it('sorts by title case-insensitively', () => {
    const rows = [album({ id: '1', name: 'zebra' }), album({ id: '2', name: 'Apple' })];
    expect(sortRows(rows, albumComparator('title', 'asc')).map((r) => r.id)).toEqual(['2', '1']);
  });

  it('sorts by artist', () => {
    const rows = [album({ id: '1', artist: 'Zoe' }), album({ id: '2', artist: 'Adam' })];
    expect(sortRows(rows, albumComparator('artist', 'asc')).map((r) => r.id)).toEqual(['2', '1']);
  });

  it('sorts by year numerically, desc = newest first', () => {
    const rows = [
      album({ id: '1', year: 1990 }),
      album({ id: '2', year: 2020 }),
      album({ id: '3', year: null }),
    ];
    const desc = sortRows(rows, albumComparator('year', 'desc'));
    expect(desc.map((r) => r.id)).toEqual(['2', '1', '3']); // null last
    const asc = sortRows(rows, albumComparator('year', 'asc'));
    expect(asc.map((r) => r.id)).toEqual(['1', '2', '3']); // null STILL last
  });

  it('sorts by date added (ISO strings), desc = newest first', () => {
    const rows = [
      album({ id: '1', created: '2023-05-01T00:00:00Z' }),
      album({ id: '2', created: '2024-07-15T00:00:00Z' }),
      album({ id: '3', created: null }),
    ];
    const desc = sortRows(rows, albumComparator('added', 'desc'));
    expect(desc.map((r) => r.id)).toEqual(['2', '1', '3']);
    const asc = sortRows(rows, albumComparator('added', 'asc'));
    expect(asc.map((r) => r.id)).toEqual(['1', '2', '3']);
  });

  it('sorts by genre, missing genres last', () => {
    const rows = [
      album({ id: '1', genre: null }),
      album({ id: '2', genre: 'Jazz' }),
      album({ id: '3', genre: 'Ambient' }),
    ];
    expect(sortRows(rows, albumComparator('genre', 'asc')).map((r) => r.id)).toEqual(['3', '2', '1']);
    expect(sortRows(rows, albumComparator('genre', 'desc')).map((r) => r.id)).toEqual(['2', '3', '1']);
  });

  it('unknown key falls back to the default (date added)', () => {
    const rows = [
      album({ id: '1', created: '2023-01-01T00:00:00Z' }),
      album({ id: '2', created: '2024-01-01T00:00:00Z' }),
    ];
    expect(sortRows(rows, albumComparator('play-count', 'desc')).map((r) => r.id)).toEqual([
      '2',
      '1',
    ]);
  });

  it('numeric titles collate naturally ("Volume 2" before "Volume 10")', () => {
    const rows = [
      album({ id: '1', name: 'Volume 10' }),
      album({ id: '2', name: 'Volume 2' }),
    ];
    expect(sortRows(rows, albumComparator('title', 'asc')).map((r) => r.id)).toEqual(['2', '1']);
  });
});

describe('artistComparator', () => {
  it('sorts by name (server default: case-insensitive)', () => {
    const rows = [artist({ id: '1', name: 'weezer' }), artist({ id: '2', name: 'Beatles' })];
    expect(sortRows(rows, artistComparator('name', 'asc')).map((r) => r.id)).toEqual(['2', '1']);
  });

  it('sorts by album count, missing counts last', () => {
    const rows = [
      artist({ id: '1', album_count: 3 }),
      artist({ id: '2', album_count: null }),
      artist({ id: '3', album_count: 12 }),
    ];
    expect(sortRows(rows, artistComparator('albums', 'desc')).map((r) => r.id)).toEqual([
      '3',
      '1',
      '2',
    ]);
  });

  it('sorts starred artists by starred date', () => {
    const rows = [
      artist({ id: '1', starred: '2024-01-01T00:00:00Z' }),
      artist({ id: '2', starred: '2025-06-01T00:00:00Z' }),
      artist({ id: '3', starred: null }),
    ];
    expect(sortRows(rows, artistComparator('starred', 'desc')).map((r) => r.id)).toEqual([
      '2',
      '1',
      '3',
    ]);
  });
});

describe('trackComparator', () => {
  it('sorts by title, artist, year and genre with nulls last', () => {
    const rows = [
      track({ id: '1', title: 'B Song', artist: 'Zed', year: 1999, genre: 'Rock' }),
      track({ id: '2', title: 'A Song', artist: 'Ace', year: 2001, genre: null }),
      track({ id: '3', title: null as unknown as string, artist: null, year: null, genre: 'Jazz' }),
    ];
    expect(sortRows(rows, trackComparator('title', 'asc')).map((r) => r.id)).toEqual(['2', '1', '3']);
    expect(sortRows(rows, trackComparator('artist', 'asc')).map((r) => r.id)).toEqual(['2', '1', '3']);
    expect(sortRows(rows, trackComparator('year', 'desc')).map((r) => r.id)).toEqual(['2', '1', '3']);
    expect(sortRows(rows, trackComparator('genre', 'asc')).map((r) => r.id)).toEqual(['3', '1', '2']); // null row 2 last
  });

  it('defaults to starred date when the key is unknown', () => {
    const rows = [track({ id: '1', starred: '2024-01-01T00:00:00Z' }), track({ id: '2', starred: '2025-01-01T00:00:00Z' })];
    expect(sortRows(rows, trackComparator('nope', 'desc')).map((r) => r.id)).toEqual(['2', '1']);
  });
});

describe('playlistComparator', () => {
  it('sorts by name, date created and track count', () => {
    const rows = [
      playlist({ id: '1', name: 'Road Trip', created: '2024-02-01T00:00:00Z', song_count: 12 }),
      playlist({ id: '2', name: 'chill', created: '2023-01-01T00:00:00Z', song_count: 5 }),
      playlist({ id: '3', name: 'Alpha', created: null, song_count: null }),
    ];
    expect(sortRows(rows, playlistComparator('name', 'asc')).map((r) => r.id)).toEqual(['3', '2', '1']);
    expect(sortRows(rows, playlistComparator('created', 'desc')).map((r) => r.id)).toEqual([
      '1',
      '2',
      '3',
    ]);
    expect(sortRows(rows, playlistComparator('tracks', 'desc')).map((r) => r.id)).toEqual([
      '1',
      '2',
      '3',
    ]);
  });
});

describe('chip comparators', () => {
  it('genre chips sort by name and album count', () => {
    const rows = [
      { genre: 'Rock', album_count: 5 },
      { genre: 'ambient', album_count: 20 },
    ];
    expect(sortRows(rows, genreChipComparator('name', 'asc')).map((r) => r.genre)).toEqual([
      'ambient',
      'Rock',
    ]);
    expect(sortRows(rows, genreChipComparator('albums', 'desc')).map((r) => r.genre)).toEqual([
      'ambient',
      'Rock',
    ]);
  });

  it('year chips sort by year (desc = newest) and album count', () => {
    const rows = [
      { year: 1990, album_count: 5 },
      { year: 2010, album_count: 9 },
      { year: 2000, album_count: 9 },
    ];
    expect(sortRows(rows, yearChipComparator('year', 'desc')).map((r) => r.year)).toEqual([
      2010, 2000, 1990,
    ]);
    expect(sortRows(rows, yearChipComparator('year', 'asc')).map((r) => r.year)).toEqual([
      1990, 2000, 2010,
    ]);
    expect(sortRows(rows, yearChipComparator('albums', 'desc')).map((r) => r.year)).toEqual([
      2010, 2000, 1990,
    ]);
  });
});

describe('downloadComparator', () => {
  const rows = [
    { title: 'B', artist: 'Zed', album: 'Beta', downloaded_at: '2024-03-01T00:00:00Z', id: '1' },
    { title: 'a', artist: 'Ace', album: 'Alpha', downloaded_at: '2024-01-01T00:00:00Z', id: '2' },
  ];
  it('sorts by date downloaded (desc default), title, artist, album', () => {
    expect(sortRows(rows, downloadComparator('downloaded', 'desc')).map((r) => r.id)).toEqual([
      '1',
      '2',
    ]);
    expect(sortRows(rows, downloadComparator('title', 'asc')).map((r) => r.id)).toEqual(['2', '1']);
    expect(sortRows(rows, downloadComparator('artist', 'asc')).map((r) => r.id)).toEqual(['2', '1']);
    expect(sortRows(rows, downloadComparator('album', 'asc')).map((r) => r.id)).toEqual(['2', '1']);
  });
});

describe('option lists (no play count — no such column exists)', () => {
  it('album/artist/playlist/track/chip options expose only real fields', () => {
    const all = [
      ...ALBUM_SORT_OPTIONS,
      ...STARRED_ALBUM_SORT_OPTIONS,
      ...ARTIST_SORT_OPTIONS,
      ...PLAYLIST_SORT_OPTIONS,
      ...GENRE_CHIP_SORT_OPTIONS,
      ...YEAR_CHIP_SORT_OPTIONS,
      ...DOWNLOAD_SORT_OPTIONS,
    ];
    for (const opt of all) {
      expect(opt.value).not.toMatch(/play|count.*play/i);
      expect(opt.label.length).toBeGreaterThan(0);
    }
  });

  it('defaults match the server ORDER BY of the queries they sit under', () => {
    // getAllAlbums / genre / year → created DESC; artists → name ASC;
    // playlists → name ASC; genres → genre ASC; years → year DESC;
    // downloads → downloaded_at DESC; starred* → starred DESC.
    expect(ALBUM_SORT_DEFAULT).toEqual({ key: 'added', dir: 'desc' });
    expect(ARTIST_SORT_OPTIONS[0]?.value).toBe('name');
    expect(PLAYLIST_SORT_OPTIONS[0]?.value).toBe('name');
    expect(GENRE_CHIP_SORT_OPTIONS[0]?.value).toBe('name');
    expect(YEAR_CHIP_SORT_OPTIONS[0]?.value).toBe('year');
    expect(DOWNLOAD_SORT_OPTIONS[0]?.value).toBe('downloaded');
  });
});

describe('defaultDirForKey', () => {
  it('gives newest-first to "when" keys, biggest-first to counts, A→Z to text', () => {
    for (const key of ['added', 'starred', 'created', 'downloaded', 'year', 'albums', 'tracks']) {
      expect(defaultDirForKey(key), key).toBe('desc');
    }
    for (const key of ['title', 'artist', 'name', 'genre', 'album']) {
      expect(defaultDirForKey(key), key).toBe('asc');
    }
  });

  it('falls back to asc for unknown keys', () => {
    expect(defaultDirForKey('something-new')).toBe('asc');
    expect(defaultDirForKey('')).toBe('asc');
  });

  it('agrees with every surface default (switching back to the default key restores it)', () => {
    // Each *_SORT_DEFAULT must equal { key, dir: defaultDirForKey(key) },
    // otherwise re-picking the default key after a toggle wouldn't reset it.
    const defaults: SortChoice[] = [
      ALBUM_SORT_DEFAULT,
      ARTIST_ALBUMS_SORT_DEFAULT,
      STARRED_ALBUM_SORT_DEFAULT,
      ARTIST_SORT_DEFAULT,
      STARRED_ARTIST_SORT_DEFAULT,
      TRACK_SORT_DEFAULT,
      PLAYLIST_SORT_DEFAULT,
      GENRE_CHIP_SORT_DEFAULT,
      YEAR_CHIP_SORT_DEFAULT,
      DOWNLOAD_SORT_DEFAULT,
    ];
    for (const choice of defaults) {
      expect(defaultDirForKey(choice.key), choice.key).toBe(choice.dir);
    }
  });
});

/**
 * Ticket 31 contract test: the option list a surface shows is the *promise*
 * that `get_*` command will accept it. Both halves live in this repo — the
 * UI options here, the allowlist in `src-tauri/src/queries/sort.rs` — so the
 * test parses the Rust source and fails when either side drifts (a key the
 * backend rejects, or a default direction that flips A→Z into Z→A).
 */
describe('sort offer lists match the backend allowlists (ticket 31)', () => {
  const rust = readFileSync('src-tauri/core/src/queries/sort.rs', 'utf8');

  function backendKeys(name: string): Array<{ key: string; default: string }> {
    const block = rust.match(new RegExp(`const ${name}: &\\[SortKey\\] = &\\[([\\s\\S]*?)\\];`));
    if (!block) throw new Error(`${name} not found in src-tauri/src/queries/sort.rs`);
    const keys = [...block[1].matchAll(/key: "([^"]+)"[\s\S]*?default: (ASC|DESC)/g)].map((m) => ({
      key: m[1],
      default: m[2].toLowerCase(),
    }));
    if (keys.length === 0) throw new Error(`parsed no keys out of ${name}`);
    return keys;
  }

  function expectWithinBackend(
    options: readonly { value: string }[],
    backendConst: string,
  ): void {
    const allowed = backendKeys(backendConst);
    for (const opt of options) {
      const match = allowed.find((k) => k.key === opt.value);
      expect(
        match,
        `"${opt.value}" is offered by the UI but missing from ${backendConst} in src-tauri/src/queries/sort.rs`,
      ).toBeDefined();
      expect(
        defaultDirForKey(opt.value),
        `default direction for "${opt.value}" disagrees with ${backendConst}`,
      ).toBe(match!.default);
    }
  }

  it('album surfaces offer only ALBUM_KEYS keys', () => {
    expectWithinBackend(ALBUM_SORT_OPTIONS, 'ALBUM_KEYS');
    expectWithinBackend(STARRED_ALBUM_SORT_OPTIONS, 'ALBUM_KEYS');
  });

  it('the artist page offers only ARTIST_ALBUM_KEYS keys', () => {
    // Same ALBUM_SORT_OPTIONS control, but get_albums_by_artist validates
    // against its own list — asserted separately so a future split shows up.
    expectWithinBackend(ALBUM_SORT_OPTIONS, 'ARTIST_ALBUM_KEYS');
  });

  it('artist surfaces offer only ARTIST_KEYS keys', () => {
    expectWithinBackend(ARTIST_SORT_OPTIONS, 'ARTIST_KEYS');
    expectWithinBackend(STARRED_ARTIST_SORT_OPTIONS, 'ARTIST_KEYS');
  });

  it('track surfaces offer only TRACK_KEYS keys', () => {
    expectWithinBackend(TRACK_SORT_OPTIONS, 'TRACK_KEYS');
  });

  it('playlist surfaces offer only PLAYLIST_KEYS keys', () => {
    expectWithinBackend(PLAYLIST_SORT_OPTIONS, 'PLAYLIST_KEYS');
  });

  it('the downloads surface offers only DOWNLOAD_KEYS keys', () => {
    expectWithinBackend(DOWNLOAD_SORT_OPTIONS, 'DOWNLOAD_KEYS');
  });

  it('genre/year chips sort client-side by design (no SQL allowlist)', () => {
    // get_albums_by_genre / get_albums_by_year take no sort params at all —
    // the chips must never grow a key that pretends otherwise.
    expect(GENRE_CHIP_SORT_OPTIONS.every((o) => typeof o.value === 'string')).toBe(true);
    expect(GENRE_CHIP_SORT_DEFAULT).toEqual({ key: 'name', dir: 'asc' });
    expect(YEAR_CHIP_SORT_DEFAULT).toEqual({ key: 'year', dir: 'desc' });
    expect(() => backendKeys('NOT_A_REAL_CONST')).toThrow(/not found/);
  });
});
