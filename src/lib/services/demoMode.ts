import { read, write } from './storage';

export const DEMO_SERVER_URL = 'https://demo.resonance.local';
export const DEMO_USERNAME = 'demo';
export const DEMO_PASSWORD = 'demo';

const PREF_DEMO_MODE = 'resonance.demo_mode';

/** Non-sensitive flag: the built-in demo library is active for this install. */
export function isDemoMode(): boolean {
  return read(PREF_DEMO_MODE, (raw) => raw === '1', false);
}

export function setDemoMode(active: boolean): void {
  write(PREF_DEMO_MODE, active ? '1' : null);
}
