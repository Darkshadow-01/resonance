import { describe, it, expect, beforeEach, vi } from 'vitest';

const store: Record<string, string> = {};
vi.stubGlobal('localStorage', {
  getItem: (key: string) => store[key] ?? null,
  setItem: (key: string, value: string) => {
    store[key] = value;
  },
  removeItem: (key: string) => {
    delete store[key];
  },
  clear: () => {
    for (const k of Object.keys(store)) delete store[k];
  },
});

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn().mockResolvedValue(undefined),
}));

import { scrobbleThreshold, notifyNowPlaying, submitScrobble } from '../scrobble';
import { invoke } from '@tauri-apps/api/core';

describe('scrobbleThreshold', () => {
  it('asks the core for the threshold — the rule is not copied here', async () => {
    vi.mocked(invoke).mockResolvedValueOnce(50);
    await expect(scrobbleThreshold(100)).resolves.toBe(50);
    expect(invoke).toHaveBeenCalledWith('scrobble_threshold', { duration: 100 });
  });
});

describe('scrobble service', () => {
  beforeEach(() => {
    localStorage.clear();
    vi.clearAllMocks();
  });

  it('notifyNowPlaying skips on a fresh install — scrobbling is opt-in', async () => {
    await notifyNowPlaying('t1');
    expect(invoke).not.toHaveBeenCalled();
  });

  it('notifyNowPlaying invokes once the user opts in', async () => {
    localStorage.setItem('resonance.scrobble_enabled', 'true');
    await notifyNowPlaying('t1');
    expect(invoke).toHaveBeenCalledWith('now_playing', { trackId: 't1' });
  });

  it('notifyNowPlaying skips when disabled', async () => {
    localStorage.setItem('resonance.scrobble_enabled', 'false');
    await notifyNowPlaying('t1');
    expect(invoke).not.toHaveBeenCalled();
  });

  it('submitScrobble skips on a fresh install — scrobbling is opt-in', async () => {
    await submitScrobble('t1', 1);
    expect(invoke).not.toHaveBeenCalled();
  });

  it('submitScrobble invokes when enabled', async () => {
    localStorage.setItem('resonance.scrobble_enabled', 'true');
    await submitScrobble('t1', 1_700_000_000_000);
    expect(invoke).toHaveBeenCalledWith('submit_scrobble', {
      trackId: 't1',
      timeMs: 1_700_000_000_000,
    });
  });

  it('submitScrobble skips when disabled', async () => {
    localStorage.setItem('resonance.scrobble_enabled', 'false');
    await submitScrobble('t1', 1);
    expect(invoke).not.toHaveBeenCalled();
  });
});
