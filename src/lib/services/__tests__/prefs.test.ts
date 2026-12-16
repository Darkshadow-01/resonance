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
  getCrossfadeSeconds,
  setCrossfadeSeconds,
  getReplayGainMode,
  setReplayGainMode,
  getRequireHttps,
  setRequireHttps,
  getVinylMode,
  setVinylMode,
  VALID_VINYL_MODES,
  DEFAULT_VINYL_MODE,
  getVinylMotion,
  setVinylMotion,
  VALID_VINYL_MOTIONS,
  DEFAULT_VINYL_MOTION,
  type VinylMotion,
  getAccentId,
  setAccentId,
  VALID_ACCENTS,
  DEFAULT_ACCENT_ID,
  getAutoBitrateEnabled,
  setAutoBitrateEnabled,
  resolveEffectiveMaxBitRate,
  getWifiMaxBitRate,
  setWifiMaxBitRate,
  getMeteredMaxBitRate,
  setMeteredMaxBitRate,
  getTranscodeFormat,
  setTranscodeFormat,
  VALID_TRANSCODE_FORMATS,
  isMeteredConnection,
  getAutoplayEnabled,
  setAutoplayEnabled,
  getSavedPlaybackPosition,
  setSavedPlaybackPosition,
  clearSavedPlaybackPosition,
  getTrackLyricsOffsetMs,
  setTrackLyricsOffsetMs,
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

  it('defaults to OFF when the key is absent (fresh install, privacy default)', () => {
    expect(getScrobbleEnabled()).toBe(false);
  });

  it('an explicit opt-in is preserved', () => {
    setScrobbleEnabled(true);
    expect(getScrobbleEnabled()).toBe(true);
    // …and survives a re-read from storage, not just the in-memory write.
    expect(localStorage.getItem('resonance.scrobble_enabled')).toBe('true');
    expect(getScrobbleEnabled()).toBe(true);
  });

  it('returns false when set to false', () => {
    setScrobbleEnabled(true);
    setScrobbleEnabled(false);
    expect(getScrobbleEnabled()).toBe(false);
  });

  it('an unrecognized stored value stays off (only "true" enables)', () => {
    localStorage.setItem('resonance.scrobble_enabled', 'banana');
    expect(getScrobbleEnabled()).toBe(false);
  });
});

describe('vinyl mode pref (tickets 26, 42)', () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it('defaults to full when the key is absent (the record is the default view)', () => {
    expect(getVinylMode()).toBe('full');
  });

  it('exposes exactly the three states the contract names', () => {
    expect(VALID_VINYL_MODES).toEqual(['full', 'simplified', 'off']);
  });

  it('persists and re-reads each of the three states', () => {
    for (const mode of VALID_VINYL_MODES) {
      setVinylMode(mode);
      expect(localStorage.getItem('resonance.vinyl_mode')).toBe(mode);
      expect(getVinylMode()).toBe(mode);
    }
  });

  it('a stored value from the old boolean era still resolves (upgrade path)', () => {
    localStorage.setItem('resonance.vinyl_mode', 'false');
    expect(getVinylMode()).toBe('off');
    localStorage.setItem('resonance.vinyl_mode', 'true');
    expect(getVinylMode()).toBe('full');
  });

  it('an unrecognized stored value behaves like no value at all', () => {
    // Same fallback as the absent key: an unknown word is not a state we
    // ship, so it resolves to the default rather than to something unlabelled.
    localStorage.setItem('resonance.vinyl_mode', 'banana');
    expect(getVinylMode()).toBe('full');
  });

  it('SSR-safe: the default is a shipped state, not a boolean flag', () => {
    expect(DEFAULT_VINYL_MODE).toBe('full');
  });
});

describe('vinyl motion pref (DESIGN §9.2)', () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it('exposes exactly the three named tokens', () => {
    expect(VALID_VINYL_MOTIONS).toEqual(['slow', 'fast', 'wobble']);
  });

  it('defaults to slow — the value that shipped, so the default does not move', () => {
    expect(getVinylMotion()).toBe('slow');
    expect(DEFAULT_VINYL_MOTION).toBe('slow');
  });

  it('persists and re-reads each token', () => {
    for (const motion of VALID_VINYL_MOTIONS) {
      setVinylMotion(motion);
      expect(localStorage.getItem('resonance.vinyl_motion')).toBe(motion);
      expect(getVinylMotion()).toBe(motion);
    }
  });

  it('degrades an unrecognized value to the default, never to an unlabelled state', () => {
    localStorage.setItem('resonance.vinyl_motion', 'sideways');
    expect(getVinylMotion()).toBe('slow');
  });

  it('clamps an out-of-union write to the default', () => {
    setVinylMotion('sideways' as unknown as VinylMotion);
    expect(localStorage.getItem('resonance.vinyl_motion')).toBe('slow');
  });
});

describe('accent pref (DESIGN §9.1)', () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it('exposes exactly the three canon presets', () => {
    expect(VALID_ACCENTS).toEqual(['amber', 'coral', 'teal']);
  });

  it('defaults to amber — the shipped colour, not a placeholder', () => {
    expect(getAccentId()).toBe('amber');
    expect(DEFAULT_ACCENT_ID).toBe('amber');
  });

  it('persists and re-reads each preset', () => {
    for (const id of VALID_ACCENTS) {
      setAccentId(id);
      expect(localStorage.getItem('resonance.accent')).toBe(id);
      expect(getAccentId()).toBe(id);
    }
  });

  it('degrades an unrecognized stored value to the default', () => {
    localStorage.setItem('resonance.accent', 'chartreuse');
    expect(getAccentId()).toBe('amber');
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

describe('crossfade prefs', () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it('defaults to 2s when never configured', () => {
    expect(getCrossfadeSeconds()).toBe(2);
  });

  it('keeps an explicitly stored 0 (off)', () => {
    localStorage.setItem('resonance.crossfade_seconds', '0');
    expect(getCrossfadeSeconds()).toBe(0);
  });

  it('persists valid crossfade seconds', () => {
    setCrossfadeSeconds(5);
    expect(getCrossfadeSeconds()).toBe(5);
    expect(localStorage.getItem('resonance.crossfade_seconds')).toBe('5');
  });

  it('falls back to the default on invalid stored value', () => {
    localStorage.setItem('resonance.crossfade_seconds', '7');
    expect(getCrossfadeSeconds()).toBe(2);
  });
});

describe('replaygain prefs', () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it('defaults to track', () => {
    expect(getReplayGainMode()).toBe('track');
  });

  it('persists valid mode', () => {
    setReplayGainMode('album');
    expect(getReplayGainMode()).toBe('album');
    expect(localStorage.getItem('resonance.replaygain_mode')).toBe('album');
  });

  it('falls back to track on invalid stored value', () => {
    localStorage.setItem('resonance.replaygain_mode', 'loud');
    expect(getReplayGainMode()).toBe('track');
  });
});

describe('require HTTPS pref', () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it('defaults to ON (privacy default — public http:// refused)', () => {
    expect(getRequireHttps()).toBe(true);
  });

  it('persists true', () => {
    setRequireHttps(true);
    expect(getRequireHttps()).toBe(true);
    expect(localStorage.getItem('resonance.require_https')).toBe('true');
  });

  it('persists an explicit opt-out (the Settings override)', () => {
    setRequireHttps(false);
    expect(getRequireHttps()).toBe(false);
    // Stored, so the override survives a restart — and only an explicit
    // 'false' turns the default off.
    expect(localStorage.getItem('resonance.require_https')).toBe('false');
    expect(getRequireHttps()).toBe(false);
  });

  it('a non-"false" stored value keeps the ON default', () => {
    localStorage.setItem('resonance.require_https', 'banana');
    expect(getRequireHttps()).toBe(true);
  });
});

describe('network-aware bitrate & autoplay prefs', () => {
  beforeEach(() => {
    localStorage.clear();
    vi.unstubAllGlobals();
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
  });

  it('caps bitrate on 2g / 3g / saveData when auto bitrate is enabled', () => {
    setMaxBitRate(0);
    setAutoBitrateEnabled(true);
    expect(getAutoBitrateEnabled()).toBe(true);

    vi.stubGlobal('navigator', { connection: { effectiveType: '2g', saveData: false } });
    expect(resolveEffectiveMaxBitRate()).toBe(128);

    vi.stubGlobal('navigator', { connection: { effectiveType: '3g', saveData: false } });
    expect(resolveEffectiveMaxBitRate()).toBe(192);

    vi.stubGlobal('navigator', { connection: { effectiveType: '4g', saveData: true } });
    expect(resolveEffectiveMaxBitRate()).toBe(128);

    vi.stubGlobal('navigator', { connection: { effectiveType: '4g', saveData: false } });
    expect(resolveEffectiveMaxBitRate()).toBe(0);
  });

  it('defaults autoplay to true and persists explicit disable', () => {
    expect(getAutoplayEnabled()).toBe(true);
    setAutoplayEnabled(false);
    expect(getAutoplayEnabled()).toBe(false);
  });

  it('resolves Wi-Fi vs metered bitrate presets and transcode format', () => {
    setWifiMaxBitRate(0);
    setMeteredMaxBitRate(192);
    expect(getWifiMaxBitRate()).toBe(0);
    expect(getMeteredMaxBitRate()).toBe(192);

    vi.stubGlobal('navigator', {
      connection: { type: 'wifi', effectiveType: '4g', saveData: false },
    });
    expect(isMeteredConnection()).toBe(false);
    expect(resolveEffectiveMaxBitRate()).toBe(0);

    vi.stubGlobal('navigator', {
      connection: { type: 'cellular', effectiveType: '4g', saveData: false },
    });
    expect(isMeteredConnection()).toBe(true);
    expect(resolveEffectiveMaxBitRate()).toBe(0);

    setAutoBitrateEnabled(true);
    expect(resolveEffectiveMaxBitRate()).toBe(192);

    expect(VALID_TRANSCODE_FORMATS).toEqual(['mp3', 'opus']);
    expect(getTranscodeFormat()).toBe('mp3');
    setTranscodeFormat('opus');
    expect(getTranscodeFormat()).toBe('opus');
  });
});

describe('playback position resume & lyrics offset prefs', () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it('persists and clears saved playback position per server key', () => {
    setSavedPlaybackPosition('https://a.example', 'tr-1', 42.34);
    expect(getSavedPlaybackPosition('https://a.example')?.trackId).toBe('tr-1');
    expect(getSavedPlaybackPosition('https://a.example')?.positionSeconds).toBe(42.3);
    expect(getSavedPlaybackPosition('https://b.example')).toBeNull();

    clearSavedPlaybackPosition('https://a.example');
    expect(getSavedPlaybackPosition('https://a.example')).toBeNull();
  });

  it('clamps per-track lyrics sync offset to [-5000, +5000] ms', () => {
    expect(getTrackLyricsOffsetMs('tr-1')).toBe(0);
    setTrackLyricsOffsetMs('tr-1', 750);
    expect(getTrackLyricsOffsetMs('tr-1')).toBe(750);
    setTrackLyricsOffsetMs('tr-1', -9000);
    expect(getTrackLyricsOffsetMs('tr-1')).toBe(-5000);
    setTrackLyricsOffsetMs('tr-1', 0);
    expect(getTrackLyricsOffsetMs('tr-1')).toBe(0);
  });
});
