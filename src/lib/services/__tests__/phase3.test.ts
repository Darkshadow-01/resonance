import { describe, it, expect, beforeEach, vi } from 'vitest';

const storageBacking: Record<string, string> = {};
vi.stubGlobal('localStorage', {
  getItem: (key: string) => storageBacking[key] ?? null,
  setItem: (key: string, value: string) => {
    storageBacking[key] = value;
  },
  removeItem: (key: string) => {
    delete storageBacking[key];
  },
  clear: () => {
    for (const k of Object.keys(storageBacking)) delete storageBacking[k];
  },
  key: (i: number) => Object.keys(storageBacking)[i] ?? null,
  get length() {
    return Object.keys(storageBacking).length;
  },
});

import { resolveAuthVaultBackend, createAuthVaultStorage } from '../authVault';
import {
  deriveDeviceEqKey,
  getAutoDeviceEqEnabled,
  setAutoDeviceEqEnabled,
  loadDeviceEqProfiles,
  getDeviceEqProfile,
  saveDeviceEqProfile,
  deleteDeviceEqProfile,
} from '../deviceEq';
import {
  classifyBufferHealth,
  buildSignalPathReport,
  parseTrackAudioFormat,
} from '../audioQuality';
import {
  getBufferProfilePreference,
  setBufferProfilePreference,
  DEFAULT_BUFFER_PROFILE,
} from '../prefs';

describe('Phase 3 services: authVault, deviceEq, buffer telemetry & prefs', () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it('routes Android vault calls through plugin:android-vault and desktop calls through secureStorage', async () => {
    expect(resolveAuthVaultBackend(true)).toEqual({ kind: 'android-keystore' });
    expect(resolveAuthVaultBackend(false)).toEqual({ kind: 'desktop-secure-storage' });

    const desktopStore = {
      getItem: vi.fn(async () => 'desk-secret'),
      setItem: vi.fn(async () => undefined),
      removeItem: vi.fn(async () => undefined),
    };
    const desktopVault = createAuthVaultStorage({
      isAndroid: () => false,
      desktopStorage: desktopStore,
    });
    expect(await desktopVault.isAvailable()).toBe(true);
    await desktopVault.setItem('k1', 'desk-secret');
    expect(await desktopVault.getItem('k1')).toBe('desk-secret');
    await desktopVault.removeItem('k1');
    expect(desktopStore.setItem).toHaveBeenCalledWith('k1', 'desk-secret');
    expect(desktopStore.removeItem).toHaveBeenCalledWith('k1');

    const invokeCmd = vi.fn(async (cmd: string) => {
      if (cmd === 'plugin:android-vault|is_available') return { available: false };
      if (cmd === 'plugin:android-vault|get_item') return { value: 'and-secret' };
      return null;
    });
    const androidVault = createAuthVaultStorage({
      isAndroid: () => true,
      invokeCmd: invokeCmd as <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>,
    });
    expect(await androidVault.isAvailable()).toBe(false);
    expect(await androidVault.getItem('k1')).toBe('and-secret');
    await androidVault.setItem('k1', 'val1');
    await androidVault.removeItem('k1');
    expect(invokeCmd).toHaveBeenCalledWith('plugin:android-vault|set_item', {
      key: 'k1',
      value: 'val1',
    });
    expect(invokeCmd).toHaveBeenCalledWith('plugin:android-vault|remove_item', { key: 'k1' });
  });

  it('derives DeviceEqKey and manages per-device EQ profiles cleanly', () => {
    expect(deriveDeviceEqKey(undefined)).toBeNull();
    expect(deriveDeviceEqKey({ id: 'hw:1,0', host: 'alsa', name: 'DAC' })).toBe('hw:1,0');
    expect(deriveDeviceEqKey({ host: 'alsa', name: 'Speakers' })).toBe('alsa:Speakers');
    expect(deriveDeviceEqKey({ name: 'Bluetooth' })).toBe('device:Bluetooth');

    expect(getAutoDeviceEqEnabled()).toBe(true);
    setAutoDeviceEqEnabled(false);
    expect(getAutoDeviceEqEnabled()).toBe(false);

    const k = deriveDeviceEqKey({ id: 'dac-a' });
    expect(k).not.toBeNull();
    if (!k) return;

    saveDeviceEqProfile({
      key: k,
      label: 'Headphone DAC',
      presetId: 'late-night',
      bands: [2, 1, 0, -1, -2, 0, 1, 2, 1, 0],
      preampDb: -2,
      clipGuard: true,
      updatedAt: 500,
    });
    expect(loadDeviceEqProfiles()).toHaveLength(1);
    expect(getDeviceEqProfile(k)?.label).toBe('Headphone DAC');

    deleteDeviceEqProfile(k);
    expect(loadDeviceEqProfiles()).toHaveLength(0);
    expect(getDeviceEqProfile(k)).toBeNull();
  });

  it('classifies buffer health and includes buffer telemetry in engine signal path report', () => {
    expect(classifyBufferHealth(null, 'standard').kind).toBe('unavailable');
    expect(
      classifyBufferHealth({
        bufferProfile: 'standard',
        bufferTargetMs: 750,
        ringCapacityFrames: 1000,
        ringAvailableFrames: 850,
        ringOccupancyPct: 85,
        underruns: 0,
        streamErrors: 0,
      }).kind,
    ).toBe('nominal');

    expect(
      classifyBufferHealth({
        bufferProfile: 'standard',
        bufferTargetMs: 750,
        ringCapacityFrames: 1000,
        ringAvailableFrames: 100,
        ringOccupancyPct: 10,
        underruns: 2,
        streamErrors: 0,
      }).kind,
    ).toBe('low');

    expect(
      classifyBufferHealth({
        bufferProfile: 'high_stability',
        bufferTargetMs: 1500,
        ringCapacityFrames: 1000,
        ringAvailableFrames: 600,
        ringOccupancyPct: 60,
        underruns: 6,
        streamErrors: 0,
      }).kind,
    ).toBe('critical');

    const source = parseTrackAudioFormat(
      {
        path: '/music/test.flac',
        suffix: 'flac',
        bit_depth: 24,
        sampling_rate: 96000,
        channel_count: 2,
      },
      0,
      'mp3',
    );
    const report = buildSignalPathReport({
      source,
      capabilities: {
        maxChannelCount: 2,
        sampleRate: 96000,
        supportsFlac: true,
        supportsAac: true,
        outputSource: 'engine',
        outputSummary: 'External DAC',
      },
      acousticPreset: 'flat',
      acousticActive: false,
      preampDb: 0,
      clipGuardActive: false,
      controllerKind: 'engine',
      isLocalOffline: false,
      bufferTelemetry: {
        bufferProfile: 'high_stability',
        bufferTargetMs: 1500,
        ringCapacityFrames: 66000,
        ringAvailableFrames: 52800,
        ringOccupancyPct: 80,
        underruns: 0,
        streamErrors: 0,
      },
    });
    expect(report.stages.some((s) => s.label === 'Processing')).toBe(true);
  });

  it('persists buffer profile preference with standard default', () => {
    expect(getBufferProfilePreference()).toBe(DEFAULT_BUFFER_PROFILE);
    setBufferProfilePreference('high_stability');
    expect(getBufferProfilePreference()).toBe('high_stability');
    localStorage.setItem('resonance.buffer_profile', 'invalid');
    expect(getBufferProfilePreference()).toBe('standard');
  });
});
