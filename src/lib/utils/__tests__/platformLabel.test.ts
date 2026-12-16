import { describe, it, expect } from 'vitest';
import { getBuildPlatformLabel } from '../platformLabel';

describe('getBuildPlatformLabel', () => {
  it('derives Desktop and Mobile labels from Tauri OS plugin internals', () => {
    expect(getBuildPlatformLabel({ tauriOsPlatform: 'linux', hasTauriInternals: true })).toBe(
      'Desktop (Linux)',
    );
    expect(getBuildPlatformLabel({ tauriOsPlatform: 'darwin', hasTauriInternals: true })).toBe(
      'Desktop (macOS)',
    );
    expect(getBuildPlatformLabel({ tauriOsPlatform: 'macos', hasTauriInternals: true })).toBe(
      'Desktop (macOS)',
    );
    expect(getBuildPlatformLabel({ tauriOsPlatform: 'windows', hasTauriInternals: true })).toBe(
      'Desktop (Windows)',
    );
    expect(getBuildPlatformLabel({ tauriOsPlatform: 'android', hasTauriInternals: true })).toBe(
      'Mobile (Android)',
    );
    expect(getBuildPlatformLabel({ tauriOsPlatform: 'ios', hasTauriInternals: true })).toBe(
      'Mobile (iOS)',
    );
  });

  it('falls back to navigator platform and userAgent hints when OS plugin internals are absent', () => {
    expect(
      getBuildPlatformLabel({
        hasTauriInternals: true,
        userAgentDataPlatform: 'macOS',
      }),
    ).toBe('Desktop (macOS)');

    expect(
      getBuildPlatformLabel({
        hasTauriInternals: false,
        navigatorPlatform: 'Win32',
      }),
    ).toBe('Web (Windows)');

    expect(
      getBuildPlatformLabel({
        hasTauriInternals: false,
        navigatorPlatform: 'MacIntel',
        maxTouchPoints: 5,
      }),
    ).toBe('Web (iOS)');

    expect(
      getBuildPlatformLabel({
        hasTauriInternals: false,
        userAgent: 'Mozilla/5.0 (Linux; Android 14)',
      }),
    ).toBe('Web (Android)');

    expect(getBuildPlatformLabel({ hasTauriInternals: false })).toBe('Web');
    expect(getBuildPlatformLabel({ hasTauriInternals: true })).toBe('Desktop');
  });
});
