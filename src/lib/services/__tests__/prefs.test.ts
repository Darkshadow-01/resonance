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

import {
  getRestoreQueueOnStartup,
  setRestoreQueueOnStartup,
  getVolume,
  setVolumePreference,
  getPlaybackSpeed,
  setPlaybackSpeedPreference,
  getScrobbleEnabled,
  setScrobbleEnabled,
} from '../prefs';

describe('prefs', () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it('defaults to true when key is absent', () => {
    expect(getRestoreQueueOnStartup()).toBe(true);
  });

  it('returns false when set to false', () => {
    setRestoreQueueOnStartup(false);
    expect(getRestoreQueueOnStartup()).toBe(false);
  });

  it('returns true when set to true', () => {
    setRestoreQueueOnStartup(false);
    setRestoreQueueOnStartup(true);
    expect(getRestoreQueueOnStartup()).toBe(true);
  });

  it('treats any non-"false" value as true', () => {
    localStorage.setItem('aurora.restore_queue_on_startup', 'true');
    expect(getRestoreQueueOnStartup()).toBe(true);

    localStorage.setItem('aurora.restore_queue_on_startup', 'banana');
    expect(getRestoreQueueOnStartup()).toBe(true);
  });
});

describe('volume prefs', () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it('defaults to 1.0 when key is absent', () => {
    expect(getVolume()).toBe(1);
  });

  it('saves and restores volume', () => {
    setVolumePreference(0.5);
    expect(getVolume()).toBe(0.5);
  });

  it('defaults to 1.0 for NaN', () => {
    localStorage.setItem('aurora.volume', 'banana');
    expect(getVolume()).toBe(1);
  });

  it('clamps negative to 0', () => {
    localStorage.setItem('aurora.volume', '-0.5');
    expect(getVolume()).toBe(0);
  });

  it('clamps > 1 to 1', () => {
    localStorage.setItem('aurora.volume', '1.5');
    expect(getVolume()).toBe(1);
  });
});

describe('playback speed prefs', () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it('defaults to 1 when key is absent', () => {
    expect(getPlaybackSpeed()).toBe(1);
  });

  it('saves and restores playback speed', () => {
    setPlaybackSpeedPreference(1.5);
    expect(getPlaybackSpeed()).toBe(1.5);
  });

  it('supports 0.5x', () => {
    setPlaybackSpeedPreference(0.5);
    expect(getPlaybackSpeed()).toBe(0.5);
  });

  it('supports 2x', () => {
    setPlaybackSpeedPreference(2);
    expect(getPlaybackSpeed()).toBe(2);
  });

  it('defaults to 1 for invalid speed', () => {
    setPlaybackSpeedPreference(1.3);
    expect(getPlaybackSpeed()).toBe(1);
  });

  it('defaults to 1 for NaN', () => {
    localStorage.setItem('aurora.playback_speed', 'banana');
    expect(getPlaybackSpeed()).toBe(1);
  });

  it('defaults to 1 for out-of-range speed', () => {
    localStorage.setItem('aurora.playback_speed', '3');
    expect(getPlaybackSpeed()).toBe(1);
  });
});

describe('scrobble prefs', () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it('defaults to true when key is absent', () => {
    expect(getScrobbleEnabled()).toBe(true);
  });

  it('returns false when set to false', () => {
    setScrobbleEnabled(false);
    expect(getScrobbleEnabled()).toBe(false);
  });

  it('returns true when set to true', () => {
    setScrobbleEnabled(false);
    setScrobbleEnabled(true);
    expect(getScrobbleEnabled()).toBe(true);
  });
});
