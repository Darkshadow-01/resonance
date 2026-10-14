import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

const { invoke } = await import('@tauri-apps/api/core');
const { getMusicFolders, setMusicFolder } = await import('../music-folders');

const mockedInvoke = vi.mocked(invoke);

describe('music-folders (ticket 38)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('reads the camelCase response the Rust command returns', async () => {
    mockedInvoke.mockResolvedValue({
      folders: [
        { id: 1, name: 'Music' },
        { id: 2, name: 'Audiobooks' },
      ],
      selectedId: 2,
    });

    await expect(getMusicFolders()).resolves.toEqual({
      folders: [
        { id: 1, name: 'Music' },
        { id: 2, name: 'Audiobooks' },
      ],
      selectedId: 2,
    });
    expect(mockedInvoke).toHaveBeenCalledWith('get_music_folders');
  });

  it('reports "all libraries" when nothing is persisted', async () => {
    mockedInvoke.mockResolvedValue({ folders: [{ id: 1, name: 'Music' }], selectedId: null });
    await expect(getMusicFolders()).resolves.toEqual({
      folders: [{ id: 1, name: 'Music' }],
      selectedId: null,
    });
  });

  /**
   * The e2e shim answers any command it does not model with `[]`, and a
   * lenient IPC layer can answer with nothing at all. Both must read as the
   * single-library case — never as a throw that would take down Settings.
   */
  it.each([[], null, undefined])('degrades to no folders for payload %#', async (payload) => {
    mockedInvoke.mockResolvedValue(payload);
    await expect(getMusicFolders()).resolves.toEqual({ folders: [], selectedId: null });
  });

  it('propagates a transport failure so the caller can stay quiet', async () => {
    mockedInvoke.mockRejectedValue(new Error('offline'));
    await expect(getMusicFolders()).rejects.toThrow('offline');
  });

  it('persists a folder id and a null (all libraries) as-is', async () => {
    mockedInvoke.mockResolvedValue(undefined);
    await setMusicFolder(2);
    expect(mockedInvoke).toHaveBeenLastCalledWith('set_music_folder', { id: 2 });

    await setMusicFolder(null);
    expect(mockedInvoke).toHaveBeenLastCalledWith('set_music_folder', { id: null });
  });
});
