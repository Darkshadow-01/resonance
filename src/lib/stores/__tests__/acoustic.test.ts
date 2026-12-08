// @vitest-environment jsdom
import { describe, it, expect, beforeEach, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
}));

import { invoke } from '@tauri-apps/api/core';
import { AcousticStore, EQ_PRESETS } from '../acoustic.svelte';

describe('AcousticStore', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.clear();
  });

  it('loads saved profile from backend and reads audio device metadata', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'get_eq_profile') {
        return { presetId: 'warm_velvet', bands: [2, 2.5, 1.5, 0.5, 0, -0.5, -1, -1.5, -2, -2.5] };
      }
      if (cmd === 'get_audio_output_device') {
        return { sampleRate: 48000, channels: 2 };
      }
      return null;
    });

    const store = new AcousticStore();
    await store.load();

    expect(store.presetId).toBe('warm_velvet');
    expect(store.bands).toHaveLength(10);
    expect(store.isNonFlat).toBe(true);
    expect(store.deviceInfo).toEqual({ sampleRate: 48000, channels: 2 });
  });

  it('selects presets, clamps individual band edits, and resets to flat', async () => {
    vi.mocked(invoke).mockResolvedValue(null);
    const store = new AcousticStore();

    await store.selectPreset('late_night');
    const lateNight = EQ_PRESETS.find((p) => p.id === 'late_night')!;
    expect(store.presetId).toBe('late_night');
    expect(store.bands).toEqual([...lateNight.bands]);

    await store.setBand(0, 99);
    expect(store.presetId).toBe('custom');
    expect(store.bands[0]).toBe(12);

    await store.setBand(1, -24);
    expect(store.bands[1]).toBe(-12);

    await store.reset();
    expect(store.presetId).toBe('flat');
    expect(store.bands).toEqual([0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    expect(store.isNonFlat).toBe(false);
  });
});
