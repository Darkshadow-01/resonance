import { describe, it, expect, vi, beforeEach } from 'vitest';
import {
  getAllArtists,
  getArtist,
  getArtistInfo,
  getAlbumById,
  getAlbumFallback,
  getAllAlbums,
  getDiscoverPicks,
  getAlbumListRemote,
  getAlbumsByArtist,
  getTracksByAlbum,
  searchLocal,
  searchRemote,
  searchLibrary,
  getStarred,
  getPlaylists,
  getPlaylistTracks,
  saveQueueState,
  loadQueueState,
  loadQueueTrackJson,
  pruneStaleQueueState,
  getGenres,
  getAlbumsByGenre,
  getYears,
  getAlbumsByYear,
  getLocalDiscovery,
  querySmartFilterTracks,
  getLibraryDecades,
  browseLibraryFacets,
} from '../queries';

const mockInvoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
}));

beforeEach(() => {
  mockInvoke.mockReset();
});

describe('getAllArtists', () => {
  it('invokes get_all_artists with null limit/offset by default', async () => {
    const artists = [{ id: 'ar-1', name: 'Radiohead' }];
    mockInvoke.mockResolvedValue(artists);
    const result = await getAllArtists();
    expect(mockInvoke).toHaveBeenCalledWith('get_all_artists', {
      limit: null,
      offset: null,
      sortBy: null,
      sortDir: null,
    });
    expect(result).toEqual(artists);
  });

  it('passes limit and offset when provided', async () => {
    mockInvoke.mockResolvedValue([]);
    await getAllArtists(60, 60);
    expect(mockInvoke).toHaveBeenCalledWith('get_all_artists', {
      limit: 60,
      offset: 60,
      sortBy: null,
      sortDir: null,
    });
  });
});

describe('getArtist', () => {
  it('invokes get_artist with artistId', async () => {
    const artist = { id: 'ar-1', name: 'Radiohead' };
    mockInvoke.mockResolvedValue(artist);
    const result = await getArtist('ar-1');
    expect(mockInvoke).toHaveBeenCalledWith('get_artist', { artistId: 'ar-1' });
    expect(result).toEqual(artist);
  });

  it('returns null for missing artist', async () => {
    mockInvoke.mockResolvedValue(null);
    const result = await getArtist('nonexistent');
    expect(result).toBeNull();
  });
});

describe('getArtistInfo', () => {
  it('invokes get_artist_info with artistId', async () => {
    const info = { bio: 'English rock band', image_url: 'https://img/x.jpg' };
    mockInvoke.mockResolvedValue(info);
    const result = await getArtistInfo('ar-1');
    expect(mockInvoke).toHaveBeenCalledWith('get_artist_info', { artistId: 'ar-1' });
    expect(result).toEqual(info);
  });
});

describe('getAlbumById', () => {
  it('invokes get_album_by_id with albumId', async () => {
    mockInvoke.mockResolvedValue(null);
    const result = await getAlbumById('al-1');
    expect(mockInvoke).toHaveBeenCalledWith('get_album_by_id', { albumId: 'al-1' });
    expect(result).toBeNull();
  });
});

describe('getAlbumFallback', () => {
  it('invokes get_album_fallback with albumId', async () => {
    const payload = {
      album: {
        id: 'al-1',
        name: 'OK Computer',
        artist: 'Radiohead',
        artist_id: 'ar-1',
        song_count: 12,
        duration: 3180,
        created: null,
        cover_art: null,
        year: 1997,
        genre: null,
        starred: null,
      },
      tracks: [],
    };
    mockInvoke.mockResolvedValue(payload);
    const result = await getAlbumFallback('al-1');
    expect(mockInvoke).toHaveBeenCalledWith('get_album_fallback', { albumId: 'al-1' });
    expect(result).toEqual(payload);
  });
});

describe('getAllAlbums', () => {
  it('invokes get_all_albums with null limit/offset by default', async () => {
    mockInvoke.mockResolvedValue([]);
    await getAllAlbums();
    expect(mockInvoke).toHaveBeenCalledWith('get_all_albums', {
      limit: null,
      offset: null,
      sortBy: null,
      sortDir: null,
    });
  });

  it('passes limit and offset when provided', async () => {
    mockInvoke.mockResolvedValue([]);
    await getAllAlbums(60, 60);
    expect(mockInvoke).toHaveBeenCalledWith('get_all_albums', {
      limit: 60,
      offset: 60,
      sortBy: null,
      sortDir: null,
    });
  });
});

describe('getDiscoverPicks', () => {
  it('invokes get_discover_picks', async () => {
    mockInvoke.mockResolvedValue([]);
    await getDiscoverPicks();
    expect(mockInvoke).toHaveBeenCalledWith('get_discover_picks');
  });
});

describe('getAlbumListRemote', () => {
  it('invokes get_album_list_remote with listType and size', async () => {
    mockInvoke.mockResolvedValue([]);
    await getAlbumListRemote('recent', 6);
    expect(mockInvoke).toHaveBeenCalledWith('get_album_list_remote', {
      listType: 'recent',
      size: 6,
    });
  });

  it('supports frequent mode', async () => {
    mockInvoke.mockResolvedValue([]);
    await getAlbumListRemote('frequent', 6);
    expect(mockInvoke).toHaveBeenCalledWith('get_album_list_remote', {
      listType: 'frequent',
      size: 6,
    });
  });
});

describe('getAlbumsByArtist', () => {
  it('invokes get_albums_by_artist with artistId', async () => {
    mockInvoke.mockResolvedValue([]);
    await getAlbumsByArtist('ar-1');
    expect(mockInvoke).toHaveBeenCalledWith('get_albums_by_artist', {
      artistId: 'ar-1',
      sortBy: null,
      sortDir: null,
    });
  });
});

describe('getTracksByAlbum', () => {
  it('invokes get_tracks_by_album with albumId', async () => {
    mockInvoke.mockResolvedValue([]);
    await getTracksByAlbum('al-1');
    expect(mockInvoke).toHaveBeenCalledWith('get_tracks_by_album', { albumId: 'al-1' });
  });
});

describe('searchLocal', () => {
  it('invokes search_local with query', async () => {
    const results = { artists: [], albums: [], tracks: [] };
    mockInvoke.mockResolvedValue(results);
    const result = await searchLocal('radiohead');
    expect(mockInvoke).toHaveBeenCalledWith('search_local', { query: 'radiohead' });
    expect(result).toEqual(results);
  });

  it('forwards section/limit/offset for a scoped page (ticket 16)', async () => {
    const page = {
      artists: [],
      albums: [],
      tracks: [],
      has_more: { artists: false, albums: false, tracks: false },
    };
    mockInvoke.mockResolvedValue(page);
    const result = await searchLocal('radiohead', { section: 'tracks', limit: 30, offset: 60 });
    expect(mockInvoke).toHaveBeenCalledWith('search_local', {
      query: 'radiohead',
      section: 'tracks',
      limit: 30,
      offset: 60,
    });
    expect(result).toEqual(page);
  });
});

describe('searchRemote', () => {
  it('invokes search_remote with query', async () => {
    const results = { artists: [], albums: [], tracks: [] };
    mockInvoke.mockResolvedValue(results);
    const result = await searchRemote('radiohead');
    expect(mockInvoke).toHaveBeenCalledWith('search_remote', { query: 'radiohead' });
    expect(result).toEqual(results);
  });
});

describe('searchLibrary', () => {
  it('returns local results when non-empty without calling remote', async () => {
    const local = {
      artists: [{ id: 'a', name: 'A', album_count: 1, cover_art: null, starred: null }],
      albums: [],
      tracks: [],
    };
    mockInvoke.mockResolvedValue(local);
    const result = await searchLibrary('a');
    expect(mockInvoke).toHaveBeenCalledTimes(1);
    expect(mockInvoke).toHaveBeenCalledWith('search_local', { query: 'a' });
    expect(result).toEqual({ results: local, source: 'local', remoteFailed: false });
  });

  it('falls back to search_remote when local empty', async () => {
    const empty = { artists: [], albums: [], tracks: [] };
    const remote = {
      artists: [],
      albums: [
        {
          id: 'al',
          name: 'Album',
          artist: 'X',
          artist_id: 'a',
          song_count: 1,
          duration: 1,
          created: null,
          cover_art: null,
          year: null,
          genre: null,
          starred: null,
        },
      ],
      tracks: [],
    };
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === 'search_local') return empty;
      if (cmd === 'search_remote') return remote;
      throw new Error(`unexpected ${cmd}`);
    });
    const result = await searchLibrary('query');
    expect(mockInvoke).toHaveBeenCalledWith('search_local', { query: 'query' });
    expect(mockInvoke).toHaveBeenCalledWith('search_remote', { query: 'query' });
    expect(result).toEqual({ results: remote, source: 'server', remoteFailed: false });
  });

  it('marks remoteFailed when remote fails', async () => {
    const empty = { artists: [], albums: [], tracks: [] };
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === 'search_local') return empty;
      if (cmd === 'search_remote') throw new Error('offline');
      throw new Error(`unexpected ${cmd}`);
    });
    const result = await searchLibrary('query');
    expect(result).toEqual({ results: empty, source: 'local', remoteFailed: true });
  });
});

describe('getStarred', () => {
  it('invokes get_starred', async () => {
    mockInvoke.mockResolvedValue({ artists: [], albums: [], tracks: [] });
    await getStarred();
    expect(mockInvoke).toHaveBeenCalledWith('get_starred', {
      artistSortBy: null,
      artistSortDir: null,
      albumSortBy: null,
      albumSortDir: null,
      trackSortBy: null,
      trackSortDir: null,
    });
  });
});

describe('getPlaylists', () => {
  it('invokes get_playlists', async () => {
    mockInvoke.mockResolvedValue([]);
    await getPlaylists();
    expect(mockInvoke).toHaveBeenCalledWith('get_playlists', {
      sortBy: null,
      sortDir: null,
    });
  });
});

describe('sort params forwarded to SQL (ticket 31)', () => {
  it('getAllAlbums forwards sortBy/sortDir', async () => {
    mockInvoke.mockResolvedValue([]);
    await getAllAlbums(60, 0, { key: 'title', dir: 'desc' });
    expect(mockInvoke).toHaveBeenCalledWith('get_all_albums', {
      limit: 60,
      offset: 0,
      sortBy: 'title',
      sortDir: 'desc',
    });
  });

  it('getAllArtists forwards sortBy/sortDir', async () => {
    mockInvoke.mockResolvedValue([]);
    await getAllArtists(60, 0, { key: 'albums', dir: 'desc' });
    expect(mockInvoke).toHaveBeenCalledWith('get_all_artists', {
      limit: 60,
      offset: 0,
      sortBy: 'albums',
      sortDir: 'desc',
    });
  });

  it('getAlbumsByArtist forwards sortBy/sortDir', async () => {
    mockInvoke.mockResolvedValue([]);
    await getAlbumsByArtist('ar-1', { key: 'added', dir: 'asc' });
    expect(mockInvoke).toHaveBeenCalledWith('get_albums_by_artist', {
      artistId: 'ar-1',
      sortBy: 'added',
      sortDir: 'asc',
    });
  });

  it('getPlaylists forwards sortBy/sortDir', async () => {
    mockInvoke.mockResolvedValue([]);
    await getPlaylists({ key: 'created', dir: 'desc' });
    expect(mockInvoke).toHaveBeenCalledWith('get_playlists', {
      sortBy: 'created',
      sortDir: 'desc',
    });
  });

  it('getStarred forwards independent per-section sorts', async () => {
    mockInvoke.mockResolvedValue({ artists: [], albums: [], tracks: [] });
    await getStarred({
      artists: { key: 'name', dir: 'asc' },
      albums: { key: 'title', dir: 'asc' },
      tracks: { key: 'play_count', dir: 'desc' },
    });
    expect(mockInvoke).toHaveBeenCalledWith('get_starred', {
      artistSortBy: 'name',
      artistSortDir: 'asc',
      albumSortBy: 'title',
      albumSortDir: 'asc',
      trackSortBy: 'play_count',
      trackSortDir: 'desc',
    });
  });
});

describe('getPlaylistTracks', () => {
  it('invokes get_playlist_tracks with playlistId', async () => {
    mockInvoke.mockResolvedValue([]);
    await getPlaylistTracks('pl-1');
    expect(mockInvoke).toHaveBeenCalledWith('get_playlist_tracks', { playlistId: 'pl-1' });
  });
});

describe('saveQueueState', () => {
  it('serializes credential-free tracks to JSON and invokes save_queue_state', async () => {
    mockInvoke.mockResolvedValue(undefined);
    const tracks = [
      { id: 't1', title: 'Song', artist: 'Artist', duration: 180, cover_art: null, starred: null },
    ];
    await saveQueueState(tracks, 0, false, 'none');
    expect(mockInvoke).toHaveBeenCalledWith('save_queue_state', {
      trackJson: JSON.stringify(tracks),
      queueIndex: 0,
      shuffle: false,
      repeatMode: 'none',
    });
    const sent = (mockInvoke.mock.calls[0] as unknown as [string, { trackJson: string }])[1]
      .trackJson;
    expect(sent).not.toContain('url');
    expect(sent).not.toContain('http');
  });
});

describe('loadQueueState', () => {
  it('invokes load_queue_state', async () => {
    const state = { tracks: [], index: 0, shuffle: false, repeat_mode: 'none' };
    mockInvoke.mockResolvedValue(state);
    const result = await loadQueueState();
    expect(mockInvoke).toHaveBeenCalledWith('load_queue_state');
    expect(result).toEqual(state);
  });

  it('returns null when no queue saved', async () => {
    mockInvoke.mockResolvedValue(null);
    const result = await loadQueueState();
    expect(result).toBeNull();
  });
});

// Ticket 03 — per-server queue isolation. The queue client holds no Tauri
// calls; persistence lives in services/queries.ts, so the server-switch
// contract is asserted against these invoke wrappers.
describe('Per-server queue isolation (ticket 03)', () => {
  const trackA = { id: 'a1', title: 'A', artist: 'X', duration: 1, cover_art: null, starred: null };
  const trackB = { id: 'b1', title: 'B', artist: 'Y', duration: 2, cover_art: null, starred: null };

  it('save passes no server identity — Rust keys the row by active server', async () => {
    mockInvoke.mockResolvedValue(undefined);
    await saveQueueState([trackA], 0, false, 'off');
    const [cmd, payload] = mockInvoke.mock.calls[0] as [string, Record<string, unknown>];
    expect(cmd).toBe('save_queue_state');
    // Exact key set: nothing server-scoped may leak into the IPC contract.
    expect(Object.keys(payload).sort()).toEqual([
      'queueIndex',
      'repeatMode',
      'shuffle',
      'trackJson',
    ]);
  });

  it('server switch: the same load resolves to the new active server queue', async () => {
    // Server A active: load returns A's persisted queue.
    mockInvoke.mockResolvedValueOnce({
      tracks: [trackA],
      index: 0,
      shuffle: false,
      repeat_mode: 'off',
    });
    const beforeSwitch = await loadQueueState();
    expect(beforeSwitch?.tracks[0]?.id).toBe('a1');

    // After switching to server B, the identical invoke — still argument-free,
    // because isolation is Rust's job (active_server_id) — returns B's queue.
    // The frontend neither forwards nor caches a server key.
    mockInvoke.mockResolvedValueOnce({
      tracks: [trackB],
      index: 0,
      shuffle: false,
      repeat_mode: 'off',
    });
    const afterSwitch = await loadQueueState();
    expect(afterSwitch?.tracks[0]?.id).toBe('b1');

    for (const call of mockInvoke.mock.calls) {
      const [cmd, args] = call as [string, unknown];
      if (cmd === 'load_queue_state') expect(args).toBeUndefined();
    }
  });
});

describe('loadQueueTrackJson', () => {
  it('invokes load_queue_track_json', async () => {
    mockInvoke.mockResolvedValue('[]');
    const result = await loadQueueTrackJson();
    expect(mockInvoke).toHaveBeenCalledWith('load_queue_track_json');
    expect(result).toBe('[]');
  });
});

describe('pruneStaleQueueState', () => {
  it('invokes prune_stale_queue_state with trackJson', async () => {
    mockInvoke.mockResolvedValue('[]');
    const result = await pruneStaleQueueState('[]');
    expect(mockInvoke).toHaveBeenCalledWith('prune_stale_queue_state', { trackJson: '[]' });
    expect(result).toBe('[]');
  });
});

describe('getGenres', () => {
  it('invokes get_genres', async () => {
    mockInvoke.mockResolvedValue([]);
    await getGenres();
    expect(mockInvoke).toHaveBeenCalledWith('get_genres');
  });
});

describe('getAlbumsByGenre', () => {
  it('invokes get_albums_by_genre with the genre and an unset page', async () => {
    mockInvoke.mockResolvedValue({ albums: [], has_more: false });
    const page = await getAlbumsByGenre('Rock');
    expect(mockInvoke).toHaveBeenCalledWith('get_albums_by_genre', {
      genre: 'Rock',
      limit: null,
      offset: null,
    });
    expect(page).toEqual({ albums: [], has_more: false });
  });

  it('forwards an explicit page and returns the envelope unchanged', async () => {
    const envelope = { albums: [{ id: 'al-2' }], has_more: true };
    mockInvoke.mockResolvedValue(envelope);
    const page = await getAlbumsByGenre('Rock', 60, 60);
    expect(mockInvoke).toHaveBeenCalledWith('get_albums_by_genre', {
      genre: 'Rock',
      limit: 60,
      offset: 60,
    });
    expect(page).toEqual(envelope);
  });
});

describe('getYears', () => {
  it('invokes get_years', async () => {
    mockInvoke.mockResolvedValue([]);
    await getYears();
    expect(mockInvoke).toHaveBeenCalledWith('get_years');
  });
});

describe('getAlbumsByYear', () => {
  it('invokes get_albums_by_year with the year and an unset page', async () => {
    mockInvoke.mockResolvedValue({ albums: [], has_more: false });
    const page = await getAlbumsByYear(1997);
    expect(mockInvoke).toHaveBeenCalledWith('get_albums_by_year', {
      year: 1997,
      limit: null,
      offset: null,
    });
    expect(page).toEqual({ albums: [], has_more: false });
  });

  it('forwards an explicit page', async () => {
    mockInvoke.mockResolvedValue({ albums: [], has_more: false });
    await getAlbumsByYear(1997, 60, 120);
    expect(mockInvoke).toHaveBeenCalledWith('get_albums_by_year', {
      year: 1997,
      limit: 60,
      offset: 120,
    });
  });
});

describe('Rank 2 SQL-backed discovery & facet queries', () => {
  it('getLocalDiscovery invokes get_local_discovery', async () => {
    const payload = { mixes: [], forgotten_albums: [], decades: [], top_genres: [] };
    mockInvoke.mockResolvedValue(payload);
    const result = await getLocalDiscovery();
    expect(mockInvoke).toHaveBeenCalledWith('get_local_discovery');
    expect(result).toEqual(payload);
  });

  it('querySmartFilterTracks forwards filter criteria to query_smart_filter_tracks', async () => {
    mockInvoke.mockResolvedValue([]);
    const filter = {
      genre: 'Jazz',
      minYear: 1990,
      maxYear: 1999,
      favoritesOnly: true,
      downloadedOnly: false,
      losslessOnly: true,
      limit: 50,
    };
    await querySmartFilterTracks(filter);
    expect(mockInvoke).toHaveBeenCalledWith('query_smart_filter_tracks', { filter });
  });

  it('getLibraryDecades invokes get_library_decades', async () => {
    mockInvoke.mockResolvedValue([2020, 2010, 1990]);
    const decades = await getLibraryDecades();
    expect(mockInvoke).toHaveBeenCalledWith('get_library_decades');
    expect(decades).toEqual([2020, 2010, 1990]);
  });

  it('browseLibraryFacets normalizes optional params and supports empty query', async () => {
    const empty = {
      artists: [],
      albums: [],
      tracks: [],
      has_more: { artists: false, albums: false, tracks: false },
    };
    mockInvoke.mockResolvedValue(empty);
    await browseLibraryFacets({
      decade: 1990,
      losslessOnly: true,
    });
    expect(mockInvoke).toHaveBeenCalledWith('browse_library_facets', {
      params: {
        query: null,
        section: null,
        genre: null,
        decade: 1990,
        losslessOnly: true,
        downloadedOnly: false,
        limit: null,
        offset: null,
      },
    });
  });
});
