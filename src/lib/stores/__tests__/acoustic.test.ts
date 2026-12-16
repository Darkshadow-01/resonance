// @vitest-environment jsdom
import { describe, it, expect, beforeEach, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
}));

import { invoke } from '@tauri-apps/api/core';
import { AcousticStore, EQ_PRESETS } from '../acoustic.svelte';
import { toast } from '../toast.svelte';

describe('AcousticStore', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.clear();
    toast.toasts = [];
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
    expect(store.effectivePreampDb).toBe(0);
  });

  it('computes effective preamp attenuation with clip guard for positive EQ boosts', async () => {
    vi.mocked(invoke).mockResolvedValue(null);
    const store = new AcousticStore();
    await store.selectPreset('warm_velvet'); // max boost +2.5 dB
    expect(store.peakBoostDb).toBe(2.5);
    expect(store.effectivePreampDb).toBe(-2.5);

    store.setPreamp(-3);
    expect(store.effectivePreampDb).toBe(-5.5);

    store.setClipGuard(false);
    expect(store.effectivePreampDb).toBe(-3);
  });

  it('enumerates output devices, serializes switches, and preserves active device on failure', async () => {
    const firstDevice = {
      id: 'wasapi:Speakers',
      name: 'Speakers',
      host: 'wasapi',
      isDefault: true,
      sharedMode: true,
      sampleRate: 48000,
      channels: 2,
      minBufferFrames: 448,
      maxBufferFrames: 4096,
    };
    const dacDevice = {
      id: 'wasapi:USB DAC',
      name: 'USB DAC',
      host: 'wasapi',
      isDefault: false,
      sharedMode: true,
      sampleRate: 96000,
      channels: 2,
      minBufferFrames: 480,
      maxBufferFrames: 2048,
    };

    const callOrder: string[] = [];
    let releaseFirst!: (val: unknown) => void;
    const firstGate = new Promise((resolve) => {
      releaseFirst = resolve;
    });

    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === 'list_audio_output_devices') return [firstDevice, dacDevice];
      if (cmd === 'get_audio_output_device') return firstDevice;
      if (cmd === 'set_audio_output_device') {
        const target = (args as { deviceId?: string | null })?.deviceId ?? 'default';
        callOrder.push(`start:${target}`);
        if (target === 'wasapi:USB DAC') {
          await firstGate;
          callOrder.push(`end:${target}`);
          return dacDevice;
        }
        throw new Error('Selected output device is no longer connected');
      }
      return null;
    });

    const store = new AcousticStore();
    await store.refreshDeviceInfo();
    const list = await store.loadOutputDevices();
    expect(list).toHaveLength(2);
    expect(store.deviceInfo?.id).toBe('wasapi:Speakers');

    // Fire two switches concurrently; second must serialize behind first and then roll back cleanly on error.
    const p1 = store.setOutputDevice('wasapi:USB DAC');
    const p2 = store.setOutputDevice('wasapi:Missing DAC');
    await new Promise((r) => setTimeout(r, 0));
    expect(callOrder).toEqual(['start:wasapi:USB DAC']);

    releaseFirst(dacDevice);
    const [res1, res2] = await Promise.all([p1, p2]);
    expect(callOrder).toEqual([
      'start:wasapi:USB DAC',
      'end:wasapi:USB DAC',
      'start:wasapi:Missing DAC',
    ]);
    expect(res1?.id).toBe('wasapi:USB DAC');
    expect(res2).toBeNull();
    // Active device stays at USB DAC after the failed second switch.
    expect(store.deviceInfo?.id).toBe('wasapi:USB DAC');
    expect(store.outputError).toContain('no longer connected');
  });

  it('surfaces launch fallback notice from engine device payload without duplicating', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'get_audio_output_device') {
        return {
          id: 'coreaudio:Built-in Output',
          name: 'Built-in Output',
          host: 'coreaudio',
          isDefault: true,
          sharedMode: false,
          sampleRate: 48000,
          channels: 2,
          fallbackNotice:
            'Saved output device "USB DAC" is unavailable; fell back to system default.',
        };
      }
      return null;
    });

    const store = new AcousticStore();
    await store.refreshDeviceInfo();
    await store.refreshDeviceInfo();

    expect(store.fallbackNotice).toContain('USB DAC');
    expect(toast.toasts).toHaveLength(1);
    expect(toast.toasts[0]?.type).toBe('warning');
    expect(toast.toasts[0]?.message).toContain('USB DAC');
  });
});
