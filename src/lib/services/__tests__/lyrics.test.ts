import { describe, it, expect, beforeEach, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
}));

import { pickBestLyrics, fetchLyrics, type StructuredLyrics } from '../lyrics';
import { invoke } from '@tauri-apps/api/core';

function lyrics(overrides: Partial<StructuredLyrics> = {}): StructuredLyrics {
  return {
    displayArtist: null,
    displayTitle: null,
    lang: 'eng',
    offset: null,
    synced: false,
    line: [{ start: null, value: 'plain' }],
    ...overrides,
  };
}

describe('pickBestLyrics', () => {
  it('returns null for empty', () => {
    expect(pickBestLyrics([])).toBeNull();
  });

  it('prefers synced entry', () => {
    const best = pickBestLyrics([
      lyrics({ synced: false, line: [{ start: null, value: 'a' }] }),
      lyrics({ synced: true, line: [{ start: 0, value: 'b' }] }),
    ]);
    expect(best?.synced).toBe(true);
    expect(best?.line[0]?.value).toBe('b');
  });

  it('skips xxx lang when possible', () => {
    const best = pickBestLyrics([
      lyrics({ lang: 'xxx', line: [{ start: null, value: 'unknown' }] }),
      lyrics({ lang: 'eng', line: [{ start: null, value: 'eng' }] }),
    ]);
    expect(best?.line[0]?.value).toBe('eng');
  });
});

describe('fetchLyrics', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('invokes get_lyrics and picks best', async () => {
    vi.mocked(invoke).mockResolvedValue([
      lyrics({ synced: false }),
      lyrics({ synced: true, line: [{ start: 0, value: 'synced' }] }),
    ]);
    const result = await fetchLyrics('t1');
    expect(invoke).toHaveBeenCalledWith('get_lyrics', { songId: 't1' });
    expect(result?.synced).toBe(true);
  });

  it('returns null on error', async () => {
    vi.mocked(invoke).mockRejectedValue(new Error('fail'));
    expect(await fetchLyrics('t1')).toBeNull();
  });
});
