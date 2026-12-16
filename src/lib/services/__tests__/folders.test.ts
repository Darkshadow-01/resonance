import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

const { invoke } = await import('@tauri-apps/api/core');
const { getMusicDirectory } = await import('../folders');

const mockedInvoke = vi.mocked(invoke);

describe('folder browsing service', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('passes a directory id through as the command argument', async () => {
    mockedInvoke.mockResolvedValue({
      id: 'ar-1',
      name: 'Radiohead',
      entries: [
        { is_dir: true, track: { id: 'al-1', title: 'OK Computer' } },
        { is_dir: false, track: { id: 'tr-1', title: 'Airbag' } },
      ],
    });

    const listing = await getMusicDirectory('ar-1');

    expect(listing.name).toBe('Radiohead');
    // `is_dir` is what separates the navigable row from the playable one; if it
    // ever arrives reversed, every song becomes a link and every folder plays.
    expect(listing.entries.map((e) => e.is_dir)).toEqual([true, false]);
    expect(mockedInvoke).toHaveBeenCalledWith('get_music_directory', { id: 'ar-1' });
  });

  /**
   * The Rust side treats `None` and `""` alike, but the service must send the
   * one the command models: a `null` id is "the root", and an empty string
   * would only be a second spelling of it.
   */
  it('asks for the root with a null id, never an empty string', async () => {
    mockedInvoke.mockResolvedValue({ id: '', name: 'Folders', entries: [] });

    await getMusicDirectory(null);

    expect(mockedInvoke).toHaveBeenCalledWith('get_music_directory', { id: null });
  });

  it('propagates a failure so the caller can tell it apart from an empty folder', async () => {
    mockedInvoke.mockRejectedValue(new Error('offline'));
    await expect(getMusicDirectory(null)).rejects.toThrow('offline');
  });
});
