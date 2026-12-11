// @vitest-environment jsdom
import { describe, it, expect, beforeEach, afterEach } from 'vitest';
import { installWebTauriShim } from '../../tauri-web-shim';

type TauriInternals = {
  invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
};

describe('Web-shim Rank 2 full-library discovery & facet queries', () => {
  let invoke: TauriInternals['invoke'];

  beforeEach(() => {
    delete (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
    installWebTauriShim({ force: true });
    invoke = (window as unknown as { __TAURI_INTERNALS__: TauriInternals }).__TAURI_INTERNALS__
      .invoke;
  });

  afterEach(() => {
    delete (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
  });

  it('builds local mixes, forgotten albums, decades, and top genres over the entire catalog', async () => {
    const discovery = (await invoke('get_local_discovery')) as {
      mixes: Array<{ id: string; tracks: Array<{ id: string }> }>;
      forgotten_albums: Array<{ id: string; name: string }>;
      decades: Array<{ decade: number; album_count: number }>;
      top_genres: Array<{ genre: string; album_count: number }>;
    };

    expect(discovery.mixes.some((m) => m.id === 'library_shuffle')).toBe(true);
    expect(discovery.forgotten_albums.length).toBeGreaterThan(0);
    expect(discovery.decades.length).toBeGreaterThan(0);
    expect(discovery.top_genres.length).toBeGreaterThan(0);
    // Ordered newest decade first
    for (let i = 1; i < discovery.decades.length; i++) {
      expect(discovery.decades[i - 1]!.decade).toBeGreaterThan(discovery.decades[i]!.decade);
    }
  });

  it('evaluates losslessOnly and facet predicates in query_smart_filter_tracks across all tracks', async () => {
    const lossless = (await invoke('query_smart_filter_tracks', {
      filter: { losslessOnly: true, limit: 200 },
    })) as Array<{ id: string; path: string | null }>;

    expect(lossless.length).toBeGreaterThan(0);
    expect(lossless.every((t) => /\.(flac|wav|aiff|aif|alac|dsf|dff)$/i.test(t.path ?? ''))).toBe(
      true,
    );

    const downloaded = (await invoke('query_smart_filter_tracks', {
      filter: { downloadedOnly: true, limit: 200 },
    })) as Array<{ id: string }>;
    expect(downloaded.length).toBeGreaterThan(0);
    expect(downloaded.length).toBeLessThanOrEqual(lossless.length + 10);
  });

  it('supports empty-query faceted browsing in browse_library_facets', async () => {
    const losslessBrowse = (await invoke('browse_library_facets', {
      params: { query: null, losslessOnly: true, limit: 50, offset: 0 },
    })) as {
      artists: Array<{ id: string }>;
      albums: Array<{ id: string }>;
      tracks: Array<{ id: string; path: string | null }>;
      has_more: { artists: boolean; albums: boolean; tracks: boolean };
    };

    expect(losslessBrowse.tracks.length).toBeGreaterThan(0);
    expect(losslessBrowse.albums.length).toBeGreaterThan(0);
    expect(
      losslessBrowse.tracks.every((t) =>
        /\.(flac|wav|aiff|aif|alac|dsf|dff)$/i.test(t.path ?? ''),
      ),
    ).toBe(true);

    const decades = (await invoke('get_library_decades')) as number[];
    expect(decades.length).toBeGreaterThan(0);

    const targetDecade = decades[0]!;
    const decadeBrowse = (await invoke('browse_library_facets', {
      params: { query: null, decade: targetDecade, limit: 50, offset: 0 },
    })) as {
      albums: Array<{ year: number | null }>;
      tracks: Array<{ year: number | null }>;
    };
    expect(decadeBrowse.albums.length + decadeBrowse.tracks.length).toBeGreaterThan(0);
    for (const al of decadeBrowse.albums) {
      expect(Math.floor((al.year ?? 0) / 10) * 10).toBe(targetDecade);
    }
  });
});
