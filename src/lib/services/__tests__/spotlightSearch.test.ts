// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { mockSearchLocal, mockSearchPlaylistsLocal, mockBrowseLibraryFacets, mockSearchRemote } =
  vi.hoisted(() => ({
    mockSearchLocal: vi.fn(),
    mockSearchPlaylistsLocal: vi.fn(),
    mockBrowseLibraryFacets: vi.fn(),
    mockSearchRemote: vi.fn(),
  }));

vi.mock('$lib/services/queries', async (importOriginal) => {
  const actual = await importOriginal<typeof import('$lib/services/queries')>();
  return {
    ...actual,
    searchLocal: mockSearchLocal,
    searchPlaylistsLocal: mockSearchPlaylistsLocal,
    browseLibraryFacets: mockBrowseLibraryFacets,
    searchRemote: mockSearchRemote,
  };
});

import {
  clearRecentSpotlightQueries,
  getRecentSpotlightQueries,
  getSpotlightGroupLabel,
  getSpotlightItemId,
  saveRecentSpotlightQuery,
  searchSpotlight,
} from '../spotlightSearch';
import { COMMANDS } from '$lib/components/CommandPalette/commands';
import type { AlbumRow, ArtistRow, PlaylistRow, TrackRow } from '$lib/services/types';

function makeTrack(overrides: Partial<TrackRow> = {}): TrackRow {
  return {
    id: 'tr-1',
    title: 'Nights in Amber',
    album: 'Warm Charcoal',
    artist: 'The Valves',
    track: 1,
    year: 2024,
    genre: 'Ambient',
    cover_art: 'cov-1',
    size: 40_000_000,
    duration: 245,
    bit_rate: 1411,
    path: '/music/nights.flac',
    album_id: 'alb-1',
    artist_id: 'art-1',
    starred: null,
    bit_depth: 24,
    sampling_rate: 96_000,
    channel_count: 2,
    suffix: 'flac',
    ...overrides,
  };
}

function makeAlbum(overrides: Partial<AlbumRow> = {}): AlbumRow {
  return {
    id: 'alb-1',
    name: 'Warm Charcoal',
    artist: 'The Valves',
    artist_id: 'art-1',
    song_count: 10,
    duration: 2400,
    created: null,
    cover_art: 'cov-1',
    year: 2024,
    genre: 'Ambient',
    starred: null,
    ...overrides,
  };
}

function makeArtist(overrides: Partial<ArtistRow> = {}): ArtistRow {
  return {
    id: 'art-1',
    name: 'The Valves',
    album_count: 3,
    cover_art: 'cov-art-1',
    starred: null,
    ...overrides,
  };
}

function makePlaylist(overrides: Partial<PlaylistRow> = {}): PlaylistRow {
  return {
    id: 'pl-1',
    name: 'Amber Late Night',
    comment: 'Warm tube mix',
    owner: 'alice',
    song_count: 12,
    duration: 3100,
    created: null,
    cover_art: 'cov-pl-1',
    smart: false,
    ...overrides,
  };
}

describe('spotlightSearch', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    clearRecentSpotlightQueries();
    mockSearchLocal.mockResolvedValue({ artists: [], albums: [], tracks: [] });
    mockSearchPlaylistsLocal.mockResolvedValue([]);
    mockBrowseLibraryFacets.mockResolvedValue({ artists: [], albums: [], tracks: [] });
    mockSearchRemote.mockResolvedValue({ artists: [], albums: [], tracks: [] });
  });

  afterEach(() => {
    clearRecentSpotlightQueries();
  });

  it('returns commands instantaneously without calling local search when query is empty in All scope', async () => {
    const res = await searchSpotlight('', 'all', COMMANDS);
    expect(res.source).toBe('commands-only');
    expect(res.items.every((item) => item.kind === 'command')).toBe(true);
    expect(res.items.length).toBe(COMMANDS.length);
    expect(mockSearchLocal).not.toHaveBeenCalled();
    expect(mockSearchPlaylistsLocal).not.toHaveBeenCalled();
  });

  it('combines local tracks, albums, artists, playlists, top match, and commands without duplicates', async () => {
    const track = makeTrack({ id: 'tr-1', title: 'Amber Glow' });
    const album = makeAlbum({ id: 'alb-1', name: 'Amber Room' });
    const artist = makeArtist({ id: 'art-1', name: 'Amber' });
    const playlist = makePlaylist({ id: 'pl-1', name: 'Amber Late Night' });

    mockSearchLocal.mockResolvedValue({
      artists: [artist],
      albums: [album],
      tracks: [track],
    });
    mockSearchPlaylistsLocal.mockResolvedValue([playlist]);

    const res = await searchSpotlight('amber', 'all', COMMANDS);

    expect(res.source).toBe('local');
    expect(res.remoteFailed).toBe(false);
    // Exact artist name match ("Amber") becomes Top Match and is not duplicated under Artists.
    expect(res.items[0]).toMatchObject({
      kind: 'top-match',
      target: { entity: 'artist', artist: { id: 'art-1' } },
    });
    expect(res.items.filter((i) => i.kind === 'artist')).toHaveLength(0);
    expect(res.items.filter((i) => i.kind === 'track')).toHaveLength(1);
    expect(res.items.filter((i) => i.kind === 'album')).toHaveLength(1);
    expect(res.items.filter((i) => i.kind === 'playlist')).toHaveLength(1);
    expect(getSpotlightGroupLabel(res.items[0]!)).toBe('Top Match');
    expect(getSpotlightItemId(res.items[0]!)).toBe('cp-opt-top-artist-art-1');
  });

  it('falls back to remote Navidrome search3 only when local music buckets are empty', async () => {
    const remoteTrack = makeTrack({ id: 'tr-remote', title: 'Remote Echo' });
    mockSearchRemote.mockResolvedValue({
      artists: [],
      albums: [],
      tracks: [remoteTrack],
    });

    const res = await searchSpotlight('remote echo', 'all', COMMANDS);
    expect(mockSearchRemote).toHaveBeenCalledWith('remote echo');
    expect(res.source).toBe('server');
    expect(res.items[0]).toMatchObject({
      kind: 'top-match',
      target: { entity: 'track', track: { id: 'tr-remote' } },
    });
  });

  it('queries lossless and downloaded scopes via browseLibraryFacets even with empty query', async () => {
    const hiRes = makeTrack({ id: 'tr-hires', title: 'Master Tape' });
    mockBrowseLibraryFacets.mockResolvedValue({
      artists: [],
      albums: [],
      tracks: [hiRes],
    });

    const lossless = await searchSpotlight('', 'lossless', COMMANDS);
    expect(mockBrowseLibraryFacets).toHaveBeenCalledWith(
      expect.objectContaining({ losslessOnly: true, downloadedOnly: false }),
    );
    expect(lossless.items).toHaveLength(1);
    expect(lossless.items[0]).toMatchObject({ kind: 'track', track: { id: 'tr-hires' } });

    await searchSpotlight('tape', 'downloaded', COMMANDS);
    expect(mockBrowseLibraryFacets).toHaveBeenLastCalledWith(
      expect.objectContaining({
        query: 'tape',
        losslessOnly: false,
        downloadedOnly: true,
      }),
    );
  });

  it('deduplicates and caps recent Spotlight search queries at 5 entries', () => {
    saveRecentSpotlightQuery('one');
    saveRecentSpotlightQuery('two');
    saveRecentSpotlightQuery('three');
    saveRecentSpotlightQuery('four');
    saveRecentSpotlightQuery('five');
    saveRecentSpotlightQuery('ONE');
    saveRecentSpotlightQuery('six');

    expect(getRecentSpotlightQueries()).toEqual(['six', 'ONE', 'five', 'four', 'three']);

    clearRecentSpotlightQueries();
    expect(getRecentSpotlightQueries()).toEqual([]);
  });
});
