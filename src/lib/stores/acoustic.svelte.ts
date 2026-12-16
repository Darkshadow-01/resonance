import { invoke } from '@tauri-apps/api/core';
import type { EqProfileDto } from '../services/types';
import { sanitizeErrorMessage } from '../utils/redact';
import { toast } from './toast.svelte';
import {
  deleteDeviceEqProfile,
  deriveDeviceEqKey,
  getAutoDeviceEqEnabled,
  getDeviceEqProfile,
  loadDeviceEqProfiles,
  saveDeviceEqProfile,
  setAutoDeviceEqEnabled,
  type DeviceEqKey,
  type DeviceEqProfile,
} from '../services/deviceEq';

export const EQ_BANDS_HZ = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000] as const;
export const EQ_BAND_LABELS = [
  '31',
  '62',
  '125',
  '250',
  '500',
  '1k',
  '2k',
  '4k',
  '8k',
  '16k',
] as const;

export type EqPresetId =
  'flat' | 'warm_velvet' | 'late_night' | 'acoustic_room' | 'vocal_presence' | 'custom';

export interface EqPreset {
  id: Exclude<EqPresetId, 'custom'>;
  label: string;
  bands: readonly number[];
}

export const EQ_PRESETS: readonly EqPreset[] = [
  { id: 'flat', label: 'Flat Reference', bands: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0] },
  {
    id: 'warm_velvet',
    label: 'Warm Velvet',
    bands: [2, 2.5, 1.5, 0.5, 0, -0.5, -1, -1.5, -2, -2.5],
  },
  { id: 'late_night', label: 'Late Night', bands: [1.5, 1, 0, -0.5, 0, 1, 1.5, 0.5, -1.5, -2] },
  {
    id: 'acoustic_room',
    label: 'Acoustic Room',
    bands: [0.5, 1, 1.5, 1, 0, 0.5, 1.5, 2, 1.5, 0.5],
  },
  {
    id: 'vocal_presence',
    label: 'Vocal Presence',
    bands: [-1, -0.5, 0, 0.5, 1.5, 2.5, 2.5, 1.5, 0.5, 0],
  },
];

export interface AudioDeviceInfo {
  id?: string | null;
  name?: string | null;
  host?: string | null;
  isDefault?: boolean;
  sharedMode?: boolean;
  sampleRate: number;
  channels: number;
  minBufferFrames?: number | null;
  maxBufferFrames?: number | null;
  fallbackNotice?: string | null;
}

export interface AudioOutputDeviceOption {
  id: string;
  name: string;
  host: string;
  isDefault: boolean;
  sharedMode: boolean;
  sampleRate: number;
  channels: number;
  minBufferFrames: number | null;
  maxBufferFrames: number | null;
}

const STORAGE_KEY = 'resonance.eq_profile';
const PREAMP_STORAGE_KEY = 'resonance.eq_preamp';

function clampDb(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.max(-12, Math.min(12, Math.round(value * 2) / 2));
}

function clampPreampDb(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.max(-12, Math.min(0, Math.round(value * 2) / 2));
}

function normalizeBands(raw: unknown): number[] {
  if (!Array.isArray(raw)) return [0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
  const out: number[] = [];
  for (let i = 0; i < EQ_BANDS_HZ.length; i++) {
    const val = raw[i];
    out.push(typeof val === 'number' ? clampDb(val) : 0);
  }
  return out;
}

function readLocalProfile(): EqProfileDto | null {
  if (typeof localStorage === 'undefined') return null;
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as Partial<EqProfileDto>;
    if (typeof parsed.presetId !== 'string') return null;
    return {
      presetId: parsed.presetId,
      bands: normalizeBands(parsed.bands),
    };
  } catch {
    return null;
  }
}

function writeLocalProfile(presetId: string, bands: number[]): void {
  if (typeof localStorage === 'undefined') return;
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify({ presetId, bands }));
  } catch {
    // Ignore storage quota errors
  }
}

function readPreampSettings(): { preampDb: number; clipGuard: boolean } {
  if (typeof localStorage === 'undefined') return { preampDb: 0, clipGuard: true };
  try {
    const raw = localStorage.getItem(PREAMP_STORAGE_KEY);
    if (!raw) return { preampDb: 0, clipGuard: true };
    const parsed = JSON.parse(raw) as { preampDb?: unknown; clipGuard?: unknown };
    return {
      preampDb: typeof parsed.preampDb === 'number' ? clampPreampDb(parsed.preampDb) : 0,
      clipGuard: typeof parsed.clipGuard === 'boolean' ? parsed.clipGuard : true,
    };
  } catch {
    return { preampDb: 0, clipGuard: true };
  }
}

function writePreampSettings(preampDb: number, clipGuard: boolean): void {
  if (typeof localStorage === 'undefined') return;
  try {
    localStorage.setItem(PREAMP_STORAGE_KEY, JSON.stringify({ preampDb, clipGuard }));
  } catch {
    // Ignore storage quota errors
  }
}

function isMissingTauriBridge(err: unknown): boolean {
  if (typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window) {
    return false;
  }
  const msg = err instanceof Error ? err.message : String(err);
  return msg.includes('__TAURI_INTERNALS__') || msg.includes("reading 'invoke'");
}

export class AcousticStore {
  presetId: string = $state('flat');
  bands: number[] = $state([0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
  preampDb: number = $state(0);
  clipGuard: boolean = $state(true);
  deviceInfo: AudioDeviceInfo | null = $state(null);
  outputDevices: AudioOutputDeviceOption[] = $state([]);
  loadingDevices: boolean = $state(false);
  switchingDevice: boolean = $state(false);
  outputError: string = $state('');
  fallbackNotice: string | null = $state(null);
  loaded: boolean = $state(false);
  autoDeviceEq: boolean = $state(getAutoDeviceEqEnabled());
  savedDeviceProfiles: DeviceEqProfile[] = $state(loadDeviceEqProfiles());

  private listeners: Array<(bands: number[], preampDb: number) => void> = [];
  private lastToastedFallback: string | null = null;
  private lastAppliedDeviceKey: DeviceEqKey | null = null;
  private switchQueue: Promise<unknown> = Promise.resolve();

  activeDeviceKey = $derived(deriveDeviceEqKey(this.deviceInfo));

  isNonFlat = $derived(this.bands.some((b) => Math.abs(b) > 0.01));

  peakBoostDb = $derived(Math.max(0, ...this.bands));

  effectivePreampDb = $derived.by(() => {
    const base = clampPreampDb(this.preampDb);
    if (!this.clipGuard || this.peakBoostDb <= 0) return base;
    return Math.max(-18, Math.min(0, Math.round((base - this.peakBoostDb) * 2) / 2));
  });

  subscribe(cb: (bands: number[], preampDb: number) => void): () => void {
    if (!this.listeners.includes(cb)) {
      this.listeners.push(cb);
    }
    cb([...this.bands], this.effectivePreampDb);
    return () => {
      this.listeners = this.listeners.filter((item) => item !== cb);
    };
  }

  private notify(): void {
    const snapshot = [...this.bands];
    const preamp = this.effectivePreampDb;
    for (const cb of [...this.listeners]) {
      cb(snapshot, preamp);
    }
  }

  applyEngineDevice(device: AudioDeviceInfo | null): void {
    this.deviceInfo = device ?? null;
    const notice = device?.fallbackNotice?.trim() || null;
    this.fallbackNotice = notice;
    if (notice && notice !== this.lastToastedFallback) {
      this.lastToastedFallback = notice;
      toast.showToast({
        type: 'warning',
        title: 'Audio output fallback',
        message: notice,
      });
    }

    const nextKey = deriveDeviceEqKey(device);
    if (nextKey && nextKey !== this.lastAppliedDeviceKey) {
      this.lastAppliedDeviceKey = nextKey;
      if (this.autoDeviceEq) {
        const saved = getDeviceEqProfile(nextKey);
        if (saved) {
          this.presetId = saved.presetId;
          this.bands = normalizeBands(saved.bands);
          this.preampDb = clampPreampDb(saved.preampDb);
          this.clipGuard = saved.clipGuard;
          writeLocalProfile(this.presetId, this.bands);
          writePreampSettings(this.preampDb, this.clipGuard);
          this.notify();
          void this.persistRemote();
        }
      }
    } else if (!nextKey) {
      this.lastAppliedDeviceKey = null;
    }
  }

  async load(): Promise<void> {
    if (this.loaded) return;
    this.loaded = true;

    const preampSaved = readPreampSettings();
    this.preampDb = preampSaved.preampDb;
    this.clipGuard = preampSaved.clipGuard;

    const local = readLocalProfile();
    if (local) {
      this.presetId = local.presetId;
      this.bands = local.bands;
    }
    this.notify();

    try {
      const remote = await invoke<EqProfileDto | null>('get_eq_profile');
      if (remote && Array.isArray(remote.bands)) {
        this.presetId = remote.presetId || 'flat';
        this.bands = normalizeBands(remote.bands);
        writeLocalProfile(this.presetId, this.bands);
        this.notify();
      }
    } catch (e) {
      if (!isMissingTauriBridge(e)) {
        console.error('Failed to load EQ profile:', sanitizeErrorMessage(e));
      }
    }

    await this.refreshDeviceInfo();
  }

  async refreshDeviceInfo(): Promise<void> {
    try {
      const device = await invoke<AudioDeviceInfo | null>('get_audio_output_device');
      this.applyEngineDevice(device ?? null);
    } catch {
      this.applyEngineDevice(null);
    }
  }

  async loadOutputDevices(): Promise<AudioOutputDeviceOption[]> {
    this.loadingDevices = true;
    try {
      const devices = await invoke<AudioOutputDeviceOption[]>('list_audio_output_devices');
      this.outputDevices = Array.isArray(devices) ? devices : [];
      return this.outputDevices;
    } catch (e) {
      if (!isMissingTauriBridge(e)) {
        this.outputError = sanitizeErrorMessage(e, 'Could not list audio output devices.');
      }
      return this.outputDevices;
    } finally {
      this.loadingDevices = false;
    }
  }

  async setOutputDevice(deviceId: string | null): Promise<AudioDeviceInfo | null> {
    const run = async (): Promise<AudioDeviceInfo | null> => {
      this.switchingDevice = true;
      this.outputError = '';
      try {
        const normalized = deviceId && deviceId !== 'default' ? deviceId : null;
        const updated = await invoke<AudioDeviceInfo>('set_audio_output_device', {
          deviceId: normalized,
        });
        this.applyEngineDevice(updated);
        void this.loadOutputDevices();
        return updated;
      } catch (e) {
        this.outputError = sanitizeErrorMessage(e, 'Could not switch audio output device.');
        return null;
      } finally {
        this.switchingDevice = false;
      }
    };

    const next = this.switchQueue.then(run, run);
    this.switchQueue = next.catch(() => {});
    return next;
  }

  private syncActiveDeviceProfile(): void {
    if (!this.autoDeviceEq) return;
    const key = this.activeDeviceKey;
    if (!key) return;
    this.savedDeviceProfiles = saveDeviceEqProfile({
      key,
      label: this.deviceInfo?.name?.trim() || key,
      presetId: this.presetId,
      bands: [...this.bands],
      preampDb: this.preampDb,
      clipGuard: this.clipGuard,
    });
  }

  setAutoDeviceEq(enabled: boolean): void {
    this.autoDeviceEq = enabled;
    setAutoDeviceEqEnabled(enabled);
    if (enabled && this.activeDeviceKey) {
      const saved = getDeviceEqProfile(this.activeDeviceKey);
      if (saved) {
        this.presetId = saved.presetId;
        this.bands = normalizeBands(saved.bands);
        this.preampDb = clampPreampDb(saved.preampDb);
        this.clipGuard = saved.clipGuard;
        writeLocalProfile(this.presetId, this.bands);
        writePreampSettings(this.preampDb, this.clipGuard);
        this.notify();
        void this.persistRemote();
      }
    }
  }

  saveCurrentForDevice(): boolean {
    const key = this.activeDeviceKey;
    if (!key) return false;
    this.savedDeviceProfiles = saveDeviceEqProfile({
      key,
      label: this.deviceInfo?.name?.trim() || key,
      presetId: this.presetId,
      bands: [...this.bands],
      preampDb: this.preampDb,
      clipGuard: this.clipGuard,
    });
    return true;
  }

  deleteSavedDeviceProfile(key: DeviceEqKey): void {
    this.savedDeviceProfiles = deleteDeviceEqProfile(key);
  }

  async selectPreset(id: Exclude<EqPresetId, 'custom'>): Promise<void> {
    const preset = EQ_PRESETS.find((p) => p.id === id);
    if (!preset) return;
    this.presetId = preset.id;
    this.bands = [...preset.bands];
    writeLocalProfile(this.presetId, this.bands);
    this.syncActiveDeviceProfile();
    this.notify();
    await this.persistRemote();
  }

  async setBand(index: number, db: number): Promise<void> {
    if (index < 0 || index >= EQ_BANDS_HZ.length) return;
    const next = [...this.bands];
    next[index] = clampDb(db);
    this.bands = next;
    this.presetId = 'custom';
    writeLocalProfile(this.presetId, this.bands);
    this.syncActiveDeviceProfile();
    this.notify();
    await this.persistRemote();
  }

  setPreamp(db: number): void {
    this.preampDb = clampPreampDb(db);
    writePreampSettings(this.preampDb, this.clipGuard);
    this.syncActiveDeviceProfile();
    this.notify();
  }

  setClipGuard(enabled: boolean): void {
    this.clipGuard = enabled;
    writePreampSettings(this.preampDb, this.clipGuard);
    this.syncActiveDeviceProfile();
    this.notify();
  }

  async reset(): Promise<void> {
    this.preampDb = 0;
    this.clipGuard = true;
    writePreampSettings(this.preampDb, this.clipGuard);
    await this.selectPreset('flat');
  }

  private async persistRemote(): Promise<void> {
    try {
      await invoke('save_eq_profile', {
        presetId: this.presetId,
        bands: [...this.bands],
      });
    } catch (e) {
      if (!isMissingTauriBridge(e)) {
        console.error('Failed to save EQ profile:', sanitizeErrorMessage(e));
      }
    }
  }
}

export const acoustic = new AcousticStore();
