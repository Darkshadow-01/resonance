import { describe, it, expect, vi, beforeEach } from 'vitest';

const mockInvoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
}));

vi.mock('../../services/playlists', () => ({
  getOpenSubsonicExtensions: () => mockInvoke('get_open_subsonic_extensions'),
}));

import { CapabilitiesStore } from '../capabilities.svelte';

describe('CapabilitiesStore', () => {
  beforeEach(() => {
    mockInvoke.mockReset();
  });

  it('optimistic before load: has() true for any extension', () => {
    const store = new CapabilitiesStore();
    expect(store.loaded).toBe(false);
    expect(store.has('songLyrics')).toBe(true);
    expect(store.supportsLyrics).toBe(true);
    expect(store.supportsReplayGain).toBe(true);
  });

  it('load with extensions enables gated features', async () => {
    mockInvoke.mockResolvedValue(['songLyrics', 'replayGain', 'comments']);
    const store = new CapabilitiesStore();
    await store.load();
    expect(store.loaded).toBe(true);
    expect(store.supportsLyrics).toBe(true);
    expect(store.supportsReplayGain).toBe(true);
    expect(store.has('tags')).toBe(false);
  });

  it('load with empty list disables gated features (classic Subsonic)', async () => {
    mockInvoke.mockResolvedValue([]);
    const store = new CapabilitiesStore();
    await store.load();
    expect(store.loaded).toBe(true);
    expect(store.supportsLyrics).toBe(false);
    expect(store.supportsReplayGain).toBe(false);
  });

  it('failed probe keeps optimistic features', async () => {
    mockInvoke.mockRejectedValue(new Error('offline'));
    const store = new CapabilitiesStore();
    await store.load();
    expect(store.loaded).toBe(false);
    expect(store.supportsLyrics).toBe(true);
  });

  it('reset clears state back to optimistic', async () => {
    mockInvoke.mockResolvedValue(['songLyrics']);
    const store = new CapabilitiesStore();
    await store.load();
    store.reset();
    expect(store.loaded).toBe(false);
    expect(store.extensions).toEqual([]);
    expect(store.has('songLyrics')).toBe(true);
  });
});
