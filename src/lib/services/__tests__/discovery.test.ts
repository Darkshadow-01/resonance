import { describe, it, expect, vi, beforeEach } from 'vitest';
import {
  getSimilarSongs,
  getRandomSongs,
  getTopSongs,
  getNowPlaying,
} from '../discovery';
import type { TrackRow } from '../types';

const mockInvoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
}));

function track(id: string, title: string): TrackRow {
  return {
    id,
    title,
    album: 'OK Computer',
    artist: 'Radiohead',
    track: 1,
    year: 1997,
    genre: 'Alt Rock',
    cover_art: 'al-1',
    size: 1000,
    duration: 260,
    bit_rate: 320,
    path: null,
    album_id: 'al-1',
    artist_id: 'ar-1',
    starred: null,
    track_gain: null,
    album_gain: null,
    track_peak: null,
    album_peak: null,
  };
}

/** Route each command to its own canned response. */
function route(responses: Record<string, unknown>): void {
  mockInvoke.mockImplementation(async (cmd: string) => {
    const value = responses[cmd];
    if (value instanceof Error) throw value;
    return value;
  });
}

beforeEach(() => {
  mockInvoke.mockReset();
  vi.spyOn(console, 'error').mockImplementation(() => {});
  vi.mocked(console.error).mockClear();
});

describe('getSimilarSongs', () => {
  it('invokes get_similar_songs_remote with trackId and count', async () => {
    route({ get_similar_songs_remote: { source: 'server', tracks: [track('tr-1', 'A')] } });
    const result = await getSimilarSongs('tr-1', 5);
    expect(mockInvoke).toHaveBeenCalledWith('get_similar_songs_remote', {
      trackId: 'tr-1',
      count: 5,
    });
    expect(result.source).toBe('server');
    expect(result.tracks).toHaveLength(1);
  });

  it('defaults count to 10', async () => {
    route({ get_similar_songs_remote: { source: 'unsupported', tracks: [] } });
    await getSimilarSongs('tr-1');
    expect(mockInvoke).toHaveBeenCalledWith('get_similar_songs_remote', {
      trackId: 'tr-1',
      count: 10,
    });
  });

  it('surfaces `unsupported` as a typed value, not an error', async () => {
    route({ get_similar_songs_remote: { source: 'unsupported', tracks: [] } });
    const result = await getSimilarSongs('tr-1');
    expect(result).toEqual({ source: 'unsupported', tracks: [] });
  });
});

describe('getTopSongs', () => {
  it('invokes get_top_songs_remote with artistName and count', async () => {
    route({ get_top_songs_remote: { source: 'server', tracks: [track('tr-2', 'B')] } });
    const result = await getTopSongs('Radiohead', 8);
    expect(mockInvoke).toHaveBeenCalledWith('get_top_songs_remote', {
      artistName: 'Radiohead',
      count: 8,
    });
    expect(result.source).toBe('server');
  });

  it('keeps `unsupported` distinct from a rejected invocation', async () => {
    route({ get_top_songs_remote: { source: 'unsupported', tracks: [] } });
    await expect(getTopSongs('Radiohead')).resolves.toEqual({
      source: 'unsupported',
      tracks: [],
    });
  });
});

describe('getNowPlaying', () => {
  it('invokes get_now_playing_remote with no arguments', async () => {
    route({
      get_now_playing_remote: {
        source: 'server',
        entries: [
          {
            id: 'tr-9',
            title: 'Karma Police',
            artist: 'Radiohead',
            album: 'OK Computer',
            duration: 260,
            cover_art: 'al-1',
            username: 'alice',
            player_name: 'Phone',
          },
        ],
      },
    });
    const result = await getNowPlaying();
    expect(mockInvoke).toHaveBeenCalledWith('get_now_playing_remote');
    expect(result.entries[0]?.username).toBe('alice');
    expect(result.entries[0]?.player_name).toBe('Phone');
  });

  it('propagates a real error (nothing to fall back to)', async () => {
    route({ get_now_playing_remote: new Error('HTTP 401') });
    await expect(getNowPlaying()).rejects.toThrow('HTTP 401');
    expect(mockInvoke).toHaveBeenCalledTimes(1);
  });
});

describe('getRandomSongs — server path', () => {
  it('returns server data without touching the local library', async () => {
    route({
      get_random_songs_remote: { source: 'server', tracks: [track('tr-3', 'C')] },
    });
    const result = await getRandomSongs(4);
    expect(mockInvoke).toHaveBeenCalledWith('get_random_songs_remote', { size: 4 });
    expect(result).toEqual({ source: 'server', tracks: [track('tr-3', 'C')] });
    expect(mockInvoke).toHaveBeenCalledTimes(1);
    expect(mockInvoke).not.toHaveBeenCalledWith('get_discover_picks', expect.anything());
  });

  it('defaults size to 10', async () => {
    route({ get_random_songs_remote: { source: 'server', tracks: [] } });
    await getRandomSongs();
    expect(mockInvoke).toHaveBeenCalledWith('get_random_songs_remote', { size: 10 });
  });
});

describe('getRandomSongs — local fallback', () => {
  const localAlbums = [{ id: 'al-1' }, { id: 'al-2' }];
  const albumOne = [track('t1', 'One'), track('t2', 'Two')];
  const albumTwo = [track('t3', 'Three')];

  it('samples locally when the server reports unsupported', async () => {
    // Per-album routing so the pool is deterministic.
    mockInvoke.mockImplementation(async (cmd: string, args?: { albumId?: string }) => {
      if (cmd === 'get_random_songs_remote') return { source: 'unsupported', tracks: [] };
      if (cmd === 'get_discover_picks') return localAlbums;
      if (cmd === 'get_tracks_by_album')
        return args?.albumId === 'al-1' ? albumOne : albumTwo;
      throw new Error(`unexpected command ${cmd}`);
    });

    const result = await getRandomSongs(3);
    expect(result.source).toBe('local');
    expect(result.tracks).toHaveLength(3);
    expect(result.tracks.map((t) => t.id).sort()).toEqual(['t1', 't2', 't3']);
  });

  it('samples locally when the server call fails outright', async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === 'get_random_songs_remote') throw new Error('network down');
      if (cmd === 'get_discover_picks') return localAlbums;
      if (cmd === 'get_tracks_by_album') return albumOne;
      throw new Error(`unexpected command ${cmd}`);
    });

    const result = await getRandomSongs(2);
    expect(result.source).toBe('local');
    expect(result.tracks).toHaveLength(2);
    expect(console.error).toHaveBeenCalledWith(
      'Remote random songs failed:',
      expect.stringContaining('network down'),
    );
  });

  it('returns unsupported when the server is unsupported and the library is empty', async () => {
    route({
      get_random_songs_remote: { source: 'unsupported', tracks: [] },
      get_discover_picks: [],
      get_tracks_by_album: [],
    });
    const result = await getRandomSongs();
    expect(result).toEqual({ source: 'unsupported', tracks: [] });
  });

  it('re-throws the real server error when no local sample exists', async () => {
    route({
      get_random_songs_remote: new Error('HTTP 401'),
      get_discover_picks: [],
      get_tracks_by_album: [],
    });
    await expect(getRandomSongs()).rejects.toThrow('HTTP 401');
  });

  it('still reports unsupported when the local sample also fails', async () => {
    route({
      get_random_songs_remote: { source: 'unsupported', tracks: [] },
      get_discover_picks: new Error('db locked'),
      get_tracks_by_album: [],
    });
    const result = await getRandomSongs();
    expect(result).toEqual({ source: 'unsupported', tracks: [] });
  });

  it('never returns an unbounded sample (caps at `size`)', async () => {
    const many = Array.from({ length: 30 }, (_, i) => track(`t${i}`, `Track ${i}`));
    route({
      get_random_songs_remote: { source: 'unsupported', tracks: [] },
      get_discover_picks: localAlbums,
      get_tracks_by_album: many,
    });
    const result = await getRandomSongs(5);
    expect(result.tracks).toHaveLength(5);
    expect(result.source).toBe('local');
  });
});
