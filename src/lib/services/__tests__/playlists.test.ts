import { describe, it, expect, vi, beforeEach } from 'vitest';
import {
  createPlaylist,
  renamePlaylist,
  deletePlaylist,
  addTrackToPlaylist,
  removeTrackFromPlaylist,
  reorderPlaylist,
  getOpenSubsonicExtensions,
} from '../playlists';

const mockInvoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
}));

beforeEach(() => {
  mockInvoke.mockReset();
});

describe('playlists service', () => {
  it('createPlaylist invokes create_playlist', async () => {
    mockInvoke.mockResolvedValue('pl-1');
    const applied = await createPlaylist('Road Trip');
    expect(mockInvoke).toHaveBeenCalledWith('create_playlist', { name: 'Road Trip' });
    expect(applied).toBe(true);
  });

  it('renamePlaylist invokes rename_playlist', async () => {
    mockInvoke.mockResolvedValue(undefined);
    await renamePlaylist('pl-1', 'New');
    expect(mockInvoke).toHaveBeenCalledWith('rename_playlist', {
      playlistId: 'pl-1',
      name: 'New',
    });
  });

  it('deletePlaylist invokes delete_playlist', async () => {
    mockInvoke.mockResolvedValue(undefined);
    await deletePlaylist('pl-1');
    expect(mockInvoke).toHaveBeenCalledWith('delete_playlist', { playlistId: 'pl-1' });
  });

  it('addTrackToPlaylist invokes add_track_to_playlist', async () => {
    mockInvoke.mockResolvedValue(undefined);
    await addTrackToPlaylist('pl-1', 'tr-1');
    expect(mockInvoke).toHaveBeenCalledWith('add_track_to_playlist', {
      playlistId: 'pl-1',
      trackId: 'tr-1',
    });
  });

  it('removeTrackFromPlaylist passes index', async () => {
    mockInvoke.mockResolvedValue(undefined);
    await removeTrackFromPlaylist('pl-1', 3);
    expect(mockInvoke).toHaveBeenCalledWith('remove_track_from_playlist', {
      playlistId: 'pl-1',
      index: 3,
    });
  });

  it('reorderPlaylist invokes reorder_playlist with trackIds', async () => {
    mockInvoke.mockResolvedValue(undefined);
    await reorderPlaylist('pl-1', ['b', 'a']);
    expect(mockInvoke).toHaveBeenCalledWith('reorder_playlist', {
      playlistId: 'pl-1',
      trackIds: ['b', 'a'],
    });
  });

  it('getOpenSubsonicExtensions returns list', async () => {
    mockInvoke.mockResolvedValue(['comments', 'replayGain']);
    const ext = await getOpenSubsonicExtensions();
    expect(mockInvoke).toHaveBeenCalledWith('get_open_subsonic_extensions');
    expect(ext).toEqual(['comments', 'replayGain']);
  });
});
