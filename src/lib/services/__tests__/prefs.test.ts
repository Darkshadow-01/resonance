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
  key: (i: number) => Object.keys(store)[i] ?? null,
  get length() {
    return Object.keys(store).length;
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
  getMaxBitRate,
  setMaxBitRate,
  migrateLegacyKeys,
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
    localStorage.setItem('resonance.restore_queue_on_startup', 'true');
    expect(getRestoreQueueOnStartup()).toBe(true);

    localStorage.setItem('resonance.restore_queue_on_startup', 'banana');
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
    localStorage.setItem('resonance.volume', 'banana');
    expect(getVolume()).toBe(1);
  });

  it('clamps negative to 0', () => {
    localStorage.setItem('resonance.volume', '-0.5');
    expect(getVolume()).toBe(0);
  });

  it('clamps > 1 to 1', () => {
    localStorage.setItem('resonance.volume', '1.5');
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
    localStorage.setItem('resonance.playback_speed', 'banana');
    expect(getPlaybackSpeed()).toBe(1);
  });

  it('defaults to 1 for out-of-range speed', () => {
    localStorage.setItem('resonance.playback_speed', '3');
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

describe('max bitrate prefs', () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it('defaults to 0 (original) when key is absent', () => {
    expect(getMaxBitRate()).toBe(0);
  });

  it('saves and restores bitrate', () => {
    setMaxBitRate(320);
    expect(getMaxBitRate()).toBe(320);
  });

  it('falls back to 0 for invalid value', () => {
    localStorage.setItem('resonance.max_bitrate', '999');
    expect(getMaxBitRate()).toBe(0);
    localStorage.setItem('resonance.max_bitrate', 'banana');
    expect(getMaxBitRate()).toBe(0);
  });
});

describe('migrateLegacyKeys', () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it('moves aurora.* keys to resonance.* and removes legacy', () => {
    localStorage.setItem('aurora.volume', '0.4');
    localStorage.setItem('aurora.scrobble_enabled', 'false');
    migrateLegacyKeys();
    expect(localStorage.getItem('resonance.volume')).toBe('0.4');
    expect(localStorage.getItem('resonance.scrobble_enabled')).toBe('false');
    expect(localStorage.getItem('aurora.volume')).toBeNull();
    expect(localStorage.getItem('aurora.scrobble_enabled')).toBeNull();
  });

  it('does not overwrite existing resonance.* value', () => {
    localStorage.setItem('aurora.volume', '0.9');
    localStorage.setItem('resonance.volume', '0.2');
    migrateLegacyKeys();
    expect(localStorage.getItem('resonance.volume')).toBe('0.2');
    expect(localStorage.getItem('aurora.volume')).toBeNull();
  });

  it('is a no-op when no legacy keys', () => {
    localStorage.setItem('resonance.volume', '1');
    migrateLegacyKeys();
    expect(localStorage.getItem('resonance.volume')).toBe('1');
  });
});
