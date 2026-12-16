/**
 * Per-output-device EQ profile store (Ticket 51).
 *
 * Uses branded device keys so caller code cannot accidentally pass an arbitrary
 * unnormalized string where a canonical device identifier belongs.
 */

export type DeviceEqKey = string & { readonly __brand: 'DeviceEqKey' };

export interface DeviceEqProfile {
  key: DeviceEqKey;
  label: string;
  presetId: string;
  bands: number[];
  preampDb: number;
  clipGuard: boolean;
  updatedAt: number;
}

export interface DeviceEqMetadata {
  id?: string | null;
  host?: string | null;
  name?: string | null;
}

const DEVICE_PROFILES_KEY = 'resonance.device_eq_profiles.v1';
const AUTO_DEVICE_EQ_KEY = 'resonance.auto_device_eq.v1';

function normalizeDeviceBands(raw: unknown): number[] {
  if (!Array.isArray(raw)) return [0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
  const out: number[] = [];
  for (let i = 0; i < 10; i++) {
    const val = raw[i];
    if (typeof val === 'number' && Number.isFinite(val)) {
      out.push(Math.max(-12, Math.min(12, Math.round(val * 2) / 2)));
    } else {
      out.push(0);
    }
  }
  return out;
}

function clampDevicePreamp(value: unknown): number {
  if (typeof value !== 'number' || !Number.isFinite(value)) return 0;
  return Math.max(-12, Math.min(0, Math.round(value * 2) / 2));
}

export function deriveDeviceEqKey(device: DeviceEqMetadata | null | undefined): DeviceEqKey | null {
  if (!device) return null;
  const id = device.id?.trim();
  if (id) return id as DeviceEqKey;
  const host = device.host?.trim();
  const name = device.name?.trim();
  if (host && name) return `${host}:${name}` as DeviceEqKey;
  if (name) return `device:${name}` as DeviceEqKey;
  return null;
}

export function getAutoDeviceEqEnabled(): boolean {
  if (typeof localStorage === 'undefined') return true;
  return localStorage.getItem(AUTO_DEVICE_EQ_KEY) !== 'false';
}

export function setAutoDeviceEqEnabled(enabled: boolean): void {
  if (typeof localStorage === 'undefined') return;
  localStorage.setItem(AUTO_DEVICE_EQ_KEY, String(enabled));
}

export function loadDeviceEqProfiles(): DeviceEqProfile[] {
  if (typeof localStorage === 'undefined') return [];
  try {
    const raw = localStorage.getItem(DEVICE_PROFILES_KEY);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    const out: DeviceEqProfile[] = [];
    for (const item of parsed) {
      if (!item || typeof item !== 'object') continue;
      const candidate = item as Partial<DeviceEqProfile>;
      if (typeof candidate.key !== 'string' || !candidate.key.trim()) continue;
      out.push({
        key: candidate.key.trim() as DeviceEqKey,
        label:
          typeof candidate.label === 'string' && candidate.label.trim()
            ? candidate.label.trim()
            : candidate.key.trim(),
        presetId: typeof candidate.presetId === 'string' ? candidate.presetId : 'custom',
        bands: normalizeDeviceBands(candidate.bands),
        preampDb: clampDevicePreamp(candidate.preampDb),
        clipGuard: typeof candidate.clipGuard === 'boolean' ? candidate.clipGuard : true,
        updatedAt: typeof candidate.updatedAt === 'number' ? candidate.updatedAt : 0,
      });
    }
    return out.sort((a, b) => b.updatedAt - a.updatedAt || a.label.localeCompare(b.label));
  } catch {
    return [];
  }
}

function writeDeviceEqProfiles(profiles: DeviceEqProfile[]): void {
  if (typeof localStorage === 'undefined') return;
  try {
    localStorage.setItem(DEVICE_PROFILES_KEY, JSON.stringify(profiles));
  } catch {
    // Ignore storage quota errors
  }
}

export function getDeviceEqProfile(key: DeviceEqKey | null | undefined): DeviceEqProfile | null {
  if (!key) return null;
  return loadDeviceEqProfiles().find((p) => p.key === key) ?? null;
}

export function saveDeviceEqProfile(
  profile: Omit<DeviceEqProfile, 'updatedAt'> & { updatedAt?: number },
): DeviceEqProfile[] {
  const normalized: DeviceEqProfile = {
    key: profile.key,
    label: profile.label.trim() || profile.key,
    presetId: profile.presetId || 'custom',
    bands: normalizeDeviceBands(profile.bands),
    preampDb: clampDevicePreamp(profile.preampDb),
    clipGuard: profile.clipGuard,
    updatedAt: typeof profile.updatedAt === 'number' ? profile.updatedAt : Date.now(),
  };
  const existing = loadDeviceEqProfiles().filter((p) => p.key !== normalized.key);
  const next = [normalized, ...existing];
  writeDeviceEqProfiles(next);
  return next;
}

export function deleteDeviceEqProfile(key: DeviceEqKey): DeviceEqProfile[] {
  const next = loadDeviceEqProfiles().filter((p) => p.key !== key);
  writeDeviceEqProfiles(next);
  return next;
}
