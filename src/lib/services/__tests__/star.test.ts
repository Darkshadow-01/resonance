import { describe, it, expect, vi, beforeEach } from 'vitest';
import { starEntity, unstarEntity, refreshStarred } from '../star';

const mockInvoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
}));

beforeEach(() => {
  mockInvoke.mockReset();
});

describe('starEntity', () => {
  it('calls invoke with star: true for track', async () => {
    mockInvoke.mockResolvedValue(undefined);
    await starEntity('tr-1', 'track');
    expect(mockInvoke).toHaveBeenCalledWith('star_entity_cmd', {
      id: 'tr-1',
      entityType: 'track',
      star: true,
    });
  });

  it('calls invoke with star: true for album', async () => {
    mockInvoke.mockResolvedValue(undefined);
    await starEntity('al-1', 'album');
    expect(mockInvoke).toHaveBeenCalledWith('star_entity_cmd', {
      id: 'al-1',
      entityType: 'album',
      star: true,
    });
  });

  it('calls invoke with star: true for artist', async () => {
    mockInvoke.mockResolvedValue(undefined);
    await starEntity('ar-1', 'artist');
    expect(mockInvoke).toHaveBeenCalledWith('star_entity_cmd', {
      id: 'ar-1',
      entityType: 'artist',
      star: true,
    });
  });

  it('propagates invoke errors', async () => {
    mockInvoke.mockRejectedValue(new Error('IPC failed'));
    await expect(starEntity('tr-1', 'track')).rejects.toThrow('IPC failed');
  });
});

describe('unstarEntity', () => {
  it('calls invoke with star: false', async () => {
    mockInvoke.mockResolvedValue(undefined);
    await unstarEntity('tr-1', 'track');
    expect(mockInvoke).toHaveBeenCalledWith('star_entity_cmd', {
      id: 'tr-1',
      entityType: 'track',
      star: false,
    });
  });

  it('propagates invoke errors', async () => {
    mockInvoke.mockRejectedValue(new Error('IPC failed'));
    await expect(unstarEntity('tr-1', 'track')).rejects.toThrow('IPC failed');
  });
});

describe('refreshStarred', () => {
  it('invokes refresh_starred', async () => {
    mockInvoke.mockResolvedValue(undefined);
    await refreshStarred();
    expect(mockInvoke).toHaveBeenCalledWith('refresh_starred');
  });

  it('propagates invoke errors', async () => {
    mockInvoke.mockRejectedValue(new Error('offline'));
    await expect(refreshStarred()).rejects.toThrow('offline');
  });
});
