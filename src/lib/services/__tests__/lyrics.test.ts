import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
}));

import { invoke } from '@tauri-apps/api/core';
import {
  fetchLyrics,
  parseEnhancedLrcLine,
  pickBestLyrics,
  type StructuredLyrics,
} from '../lyrics';

describe('lyrics service', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    if (typeof localStorage !== 'undefined') localStorage.clear();
  });

  it('parses Enhanced LRC inline word timestamps cleanly', () => {
    const parsed = parseEnhancedLrcLine('<00:03.50>Warm <00:04.20>filament <00:05.05>glow');
    expect(parsed.value).toBe('Warm filament glow');
    expect(parsed.words).toEqual([
      { start: 3500, text: 'Warm' },
      { start: 4200, text: 'filament' },
      { start: 5050, text: 'glow' },
    ]);
  });

  it('leaves plain lyric lines untouched without inventing word entries', () => {
    const parsed = parseEnhancedLrcLine('Just a plain lyric line');
    expect(parsed.value).toBe('Just a plain lyric line');
    expect(parsed.words).toBeUndefined();
  });

  it('prefers synced LRCLIB over plain-text server lyrics when LRCLIB is opted in', async () => {
    const plainServer: StructuredLyrics = {
      displayArtist: 'Aurora',
      displayTitle: 'Wave',
      lang: 'eng',
      offset: 0,
      synced: false,
      line: [{ start: null, value: 'Unsynced verse' }],
    };
    const syncedLrclib: StructuredLyrics = {
      displayArtist: 'Aurora',
      displayTitle: 'Wave',
      lang: 'eng',
      offset: 0,
      synced: true,
      line: [{ start: 1000, value: '<00:01.00>Synced <00:01.50>verse' }],
    };

    const storage = new Map<string, string>([['resonance.lrclib_enabled', 'true']]);
    vi.stubGlobal('localStorage', {
      getItem: (k: string) => storage.get(k) ?? null,
      setItem: (k: string, v: string) => storage.set(k, v),
      removeItem: (k: string) => storage.delete(k),
      clear: () => storage.clear(),
    });

    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'get_lyrics') return [plainServer];
      if (cmd === 'fetch_lrclib_lyrics') return syncedLrclib;
      return null;
    });

    const result = await fetchLyrics('t1', { title: 'Wave', artist: 'Aurora', duration: 200 });
    expect(result?.synced).toBe(true);
    expect(result?.source).toBe('lrclib');
    expect(result?.line[0]?.words).toHaveLength(2);
    vi.unstubAllGlobals();
  });

  it('pickBestLyrics chooses synced entries before non-xxx plain text', () => {
    const plain: StructuredLyrics = {
      displayArtist: null,
      displayTitle: null,
      lang: 'eng',
      offset: null,
      synced: false,
      line: [{ start: null, value: 'A' }],
    };
    const synced: StructuredLyrics = {
      displayArtist: null,
      displayTitle: null,
      lang: 'eng',
      offset: null,
      synced: true,
      line: [{ start: 0, value: 'B' }],
    };
    expect(pickBestLyrics([plain, synced])?.line[0]?.value).toBe('B');
  });
});
