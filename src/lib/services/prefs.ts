const STORAGE_PREFIX = 'resonance.';

/** One-time migrate aurora.* localStorage keys to resonance.* */
export function migrateLegacyKeys(): void {
  if (typeof localStorage === 'undefined') return;
  const legacy: string[] = [];
  for (let i = 0; i < localStorage.length; i++) {
    const k = localStorage.key(i);
    if (k && k.startsWith('aurora.')) legacy.push(k);
  }
  for (const oldKey of legacy) {
    const newKey = STORAGE_PREFIX + oldKey.slice('aurora.'.length);
    if (localStorage.getItem(newKey) === null) {
      const val = localStorage.getItem(oldKey);
      if (val !== null) localStorage.setItem(newKey, val);
    }
    localStorage.removeItem(oldKey);
  }
}

const PREF_RESTORE_QUEUE = STORAGE_PREFIX + 'restore_queue_on_startup';

export function getRestoreQueueOnStartup(): boolean {
  if (typeof localStorage === 'undefined') return true;
  const val = localStorage.getItem(PREF_RESTORE_QUEUE);
  return val !== 'false';
}

export function setRestoreQueueOnStartup(value: boolean): void {
  if (typeof localStorage === 'undefined') return;
  localStorage.setItem(PREF_RESTORE_QUEUE, String(value));
}

const PREF_VOLUME = STORAGE_PREFIX + 'volume';
const DEFAULT_VOLUME = 1;

export function getVolume(): number {
  if (typeof localStorage === 'undefined') return DEFAULT_VOLUME;
  const raw = localStorage.getItem(PREF_VOLUME);
  if (raw === null) return DEFAULT_VOLUME;
  const n = Number(raw);
  if (!Number.isFinite(n)) return DEFAULT_VOLUME;
  return Math.max(0, Math.min(1, n));
}

export function setVolumePreference(vol: number): void {
  if (typeof localStorage === 'undefined') return;
  localStorage.setItem(PREF_VOLUME, String(Math.max(0, Math.min(1, vol))));
}

const PREF_PLAYBACK_SPEED = STORAGE_PREFIX + 'playback_speed';
const DEFAULT_SPEED = 1;
export const VALID_SPEEDS = [0.5, 1, 1.5, 2];

export function getPlaybackSpeed(): number {
  if (typeof localStorage === 'undefined') return DEFAULT_SPEED;
  const raw = localStorage.getItem(PREF_PLAYBACK_SPEED);
  if (raw === null) return DEFAULT_SPEED;
  const n = Number(raw);
  if (!Number.isFinite(n)) return DEFAULT_SPEED;
  return VALID_SPEEDS.includes(n) ? n : DEFAULT_SPEED;
}

export function setPlaybackSpeedPreference(speed: number): void {
  if (typeof localStorage === 'undefined') return;
  const clamped = VALID_SPEEDS.includes(speed) ? speed : DEFAULT_SPEED;
  localStorage.setItem(PREF_PLAYBACK_SPEED, String(clamped));
}

const PREF_SCOBBLE = STORAGE_PREFIX + 'scrobble_enabled';

export function getScrobbleEnabled(): boolean {
  if (typeof localStorage === 'undefined') return true;
  const val = localStorage.getItem(PREF_SCOBBLE);
  return val !== 'false';
}

export function setScrobbleEnabled(value: boolean): void {
  if (typeof localStorage === 'undefined') return;
  localStorage.setItem(PREF_SCOBBLE, String(value));
}

/** Subsonic maxBitRate kbps. 0 = original (no param). */
export const VALID_BITRATES = [0, 128, 192, 256, 320] as const;
export type MaxBitRate = (typeof VALID_BITRATES)[number];

export function getMaxBitRate(): MaxBitRate {
  if (typeof localStorage === 'undefined') return 0;
  const raw = localStorage.getItem(STORAGE_PREFIX + 'max_bitrate');
  const n = Number(raw);
  if (!Number.isFinite(n)) return 0;
  return (VALID_BITRATES as readonly number[]).includes(n) ? (n as MaxBitRate) : 0;
}

export function setMaxBitRate(value: MaxBitRate): void {
  if (typeof localStorage === 'undefined') return;
  const clamped = (VALID_BITRATES as readonly number[]).includes(value) ? value : 0;
  localStorage.setItem(STORAGE_PREFIX + 'max_bitrate', String(clamped));
}
