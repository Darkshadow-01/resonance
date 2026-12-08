import { invoke } from '@tauri-apps/api/core';
import type { EqProfileDto } from '../services/types';
import { sanitizeErrorMessage } from '../utils/redact';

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
  sampleRate: number;
  channels: number;
}

const STORAGE_KEY = 'resonance.eq_profile';

function clampDb(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.max(-12, Math.min(12, Math.round(value * 2) / 2));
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
  deviceInfo: AudioDeviceInfo | null = $state(null);
  loaded: boolean = $state(false);

  private listeners: Array<(bands: number[]) => void> = [];

  isNonFlat = $derived(this.bands.some((b) => Math.abs(b) > 0.01));

  subscribe(cb: (bands: number[]) => void): () => void {
    if (!this.listeners.includes(cb)) {
      this.listeners.push(cb);
    }
    cb([...this.bands]);
    return () => {
      this.listeners = this.listeners.filter((item) => item !== cb);
    };
  }

  private notify(): void {
    const snapshot = [...this.bands];
    for (const cb of [...this.listeners]) {
      cb(snapshot);
    }
  }

  async load(): Promise<void> {
    if (this.loaded) return;
    this.loaded = true;

    const local = readLocalProfile();
    if (local) {
      this.presetId = local.presetId;
      this.bands = local.bands;
      this.notify();
    }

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
      this.deviceInfo = device ?? null;
    } catch {
      this.deviceInfo = null;
    }
  }

  async selectPreset(id: Exclude<EqPresetId, 'custom'>): Promise<void> {
    const preset = EQ_PRESETS.find((p) => p.id === id);
    if (!preset) return;
    this.presetId = preset.id;
    this.bands = [...preset.bands];
    writeLocalProfile(this.presetId, this.bands);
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
    this.notify();
    await this.persistRemote();
  }

  async reset(): Promise<void> {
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
