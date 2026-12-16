// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { installWebTauriShim } from '../tauri-web-shim';

interface ShimInternals {
  invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
}

describe('tauri-web-shim queue persistence & server play queue', () => {
  afterEach(() => {
    const win = window as unknown as Record<string, unknown>;
    delete win.__TAURI_INTERNALS__;
    delete win.__RESONANCE_WEB_SHIM__;
    delete win.__TAURI_EVENT_PLUGIN_INTERNALS__;
    delete win.__TAURI_OS_PLUGIN_INTERNALS__;
    delete win.__RESONANCE_DEMO_HOST__;
    delete win.__RESONANCE_DEMO_COVER_URL__;
    delete win.__RESONANCE_DEMO_STREAM_URL__;
  });

  it('returns null (not []) for get_server_play_queue initially and restores saved server queue', async () => {
    installWebTauriShim({ force: true });
    const internals = (window as unknown as { __TAURI_INTERNALS__: ShimInternals })
      .__TAURI_INTERNALS__;

    expect(await internals.invoke('get_server_play_queue')).toBeNull();

    const tracks = (await internals.invoke('get_all_albums')) as Array<{ id: string }>;
    expect(tracks.length).toBeGreaterThan(0);
    const albumTracks = (await internals.invoke('get_tracks_by_album', {
      albumId: tracks[0]!.id,
    })) as Array<{ id: string }>;
    expect(albumTracks.length).toBeGreaterThan(0);

    await internals.invoke('save_server_play_queue', {
      songIds: albumTracks.map((t) => t.id),
      current: albumTracks[0]!.id,
      positionMs: 12_500,
    });

    const loaded = (await internals.invoke('get_server_play_queue')) as {
      tracks: Array<{ id: string }>;
      index: number;
      position_ms: number;
    } | null;
    expect(loaded).not.toBeNull();
    expect(Array.isArray(loaded!.tracks)).toBe(true);
    expect(loaded!.tracks.length).toBe(albumTracks.length);
    expect(loaded!.index).toBe(0);
    expect(loaded!.position_ms).toBe(12_500);
  });

  it('returns a valid QueueState with tracks array from load_queue_state after save_queue_state', async () => {
    installWebTauriShim({ force: true });
    const internals = (window as unknown as { __TAURI_INTERNALS__: ShimInternals })
      .__TAURI_INTERNALS__;

    expect(await internals.invoke('load_queue_state')).toBeNull();

    const sampleTracks = [
      { id: 't1', title: 'One', artist: 'Artist', duration: 180, cover_art: null, starred: null },
    ];
    await internals.invoke('save_queue_state', {
      trackJson: JSON.stringify(sampleTracks),
      queueIndex: 0,
      shuffle: true,
      repeatMode: 'all',
    });

    const state = (await internals.invoke('load_queue_state')) as {
      tracks: unknown[];
      index: number;
      shuffle: boolean;
      repeat_mode: string;
    } | null;
    expect(state).toEqual({
      tracks: sampleTracks,
      index: 0,
      shuffle: true,
      repeat_mode: 'all',
    });
  });

  it('runs PlayerStore.restoreQueue cleanly against the installed web shim without console errors', async () => {
    installWebTauriShim({ force: true });
    const consoleSpy = vi.spyOn(console, 'error').mockImplementation(() => {});
    const { PlayerStore } = await import('../stores/player.svelte');

    const store = new PlayerStore();
    await store.restoreQueue();
    expect(consoleSpy).not.toHaveBeenCalled();
    store.destroy();
    consoleSpy.mockRestore();
  });
});
