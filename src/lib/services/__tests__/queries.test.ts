import { describe, it, expect, vi, beforeEach } from 'vitest';
import {
  getAllArtists,
  getArtist,
  getAllAlbums,
  getDiscoverPicks,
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
    });
    expect(result).toEqual(artists);
  });

  it('passes limit and offset when provided', async () => {
    mockInvoke.mockResolvedValue([]);
    await getAllArtists(60, 60);
    expect(mockInvoke).toHaveBeenCalledWith('get_all_artists', {
      limit: 60,
      offset: 60,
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

describe('getAllAlbums', () => {
  it('invokes get_all_albums with null limit/offset by default', async () => {
    mockInvoke.mockResolvedValue([]);
    await getAllAlbums();
    expect(mockInvoke).toHaveBeenCalledWith('get_all_albums', {
      limit: null,
      offset: null,
    });
  });

  it('passes limit and offset when provided', async () => {
    mockInvoke.mockResolvedValue([]);
    await getAllAlbums(60, 60);
    expect(mockInvoke).toHaveBeenCalledWith('get_all_albums', {
      limit: 60,
      offset: 60,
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

describe('getAlbumsByArtist', () => {
  it('invokes get_albums_by_artist with artistId', async () => {
    mockInvoke.mockResolvedValue([]);
    await getAlbumsByArtist('ar-1');
    expect(mockInvoke).toHaveBeenCalledWith('get_albums_by_artist', { artistId: 'ar-1' });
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
    expect(result).toEqual(local);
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
    expect(result).toEqual(remote);
  });

  it('returns empty local when remote fails', async () => {
    const empty = { artists: [], albums: [], tracks: [] };
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === 'search_local') return empty;
      if (cmd === 'search_remote') throw new Error('offline');
      throw new Error(`unexpected ${cmd}`);
    });
    const result = await searchLibrary('query');
    expect(result).toEqual(empty);
  });
});

describe('getStarred', () => {
  it('invokes get_starred', async () => {
    mockInvoke.mockResolvedValue({ artists: [], albums: [], tracks: [] });
    await getStarred();
    expect(mockInvoke).toHaveBeenCalledWith('get_starred');
  });
});

describe('getPlaylists', () => {
  it('invokes get_playlists', async () => {
    mockInvoke.mockResolvedValue([]);
    await getPlaylists();
    expect(mockInvoke).toHaveBeenCalledWith('get_playlists');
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
  it('invokes get_albums_by_genre with genre', async () => {
    mockInvoke.mockResolvedValue([]);
    await getAlbumsByGenre('Rock');
    expect(mockInvoke).toHaveBeenCalledWith('get_albums_by_genre', { genre: 'Rock' });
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
  it('invokes get_albums_by_year with year', async () => {
    mockInvoke.mockResolvedValue([]);
    await getAlbumsByYear(1997);
    expect(mockInvoke).toHaveBeenCalledWith('get_albums_by_year', { year: 1997 });
  });
});
