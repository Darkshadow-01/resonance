const PREF_RESTORE_QUEUE = 'aurora.restore_queue_on_startup';

export function getRestoreQueueOnStartup(): boolean {
  if (typeof localStorage === 'undefined') return true;
  const val = localStorage.getItem(PREF_RESTORE_QUEUE);
  return val !== 'false';
}

export function setRestoreQueueOnStartup(value: boolean): void {
  if (typeof localStorage === 'undefined') return;
  localStorage.setItem(PREF_RESTORE_QUEUE, String(value));
}

const PREF_VOLUME = 'aurora.volume';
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

const PREF_PLAYBACK_SPEED = 'aurora.playback_speed';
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

const PREF_SCOBBLE = 'aurora.scrobble_enabled';

export function getScrobbleEnabled(): boolean {
  if (typeof localStorage === 'undefined') return true;
  const val = localStorage.getItem(PREF_SCOBBLE);
  return val !== 'false';
}

export function setScrobbleEnabled(value: boolean): void {
  if (typeof localStorage === 'undefined') return;
  localStorage.setItem(PREF_SCOBBLE, String(value));
}
