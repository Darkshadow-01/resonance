// @vitest-environment jsdom
import { describe, it, expect, afterEach } from 'vitest';
import {
  getPlatformDisplayLabel,
  setPlatformOverrideForTesting,
} from '../platform';

describe('getPlatformDisplayLabel', () => {
  afterEach(() => {
    setPlatformOverrideForTesting(null);
  });

  it('identifies desktop platforms dynamically', () => {
    expect(getPlatformDisplayLabel({ platform: 'Linux x86_64', isWebShim: false })).toBe(
      'Desktop (Linux)',
    );
    expect(getPlatformDisplayLabel({ platform: 'MacIntel', isWebShim: false })).toBe(
      'Desktop (macOS)',
    );
    expect(getPlatformDisplayLabel({ platform: 'Win32', isWebShim: false })).toBe(
      'Desktop (Windows)',
    );
  });

  it('identifies mobile platforms dynamically and honors test overrides', () => {
    expect(
      getPlatformDisplayLabel({
        userAgent: 'Mozilla/5.0 (Linux; Android 14)',
        isWebShim: false,
      }),
    ).toBe('Mobile (Android)');
    expect(
      getPlatformDisplayLabel({
        userAgent: 'Mozilla/5.0 (iPhone; CPU iPhone OS 17_0)',
        isWebShim: false,
      }),
    ).toBe('Mobile (iOS)');

    setPlatformOverrideForTesting('android');
    expect(getPlatformDisplayLabel({ isWebShim: false })).toBe('Mobile (Android)');
    setPlatformOverrideForTesting('ios');
    expect(getPlatformDisplayLabel({ isWebShim: false })).toBe('Mobile (iOS)');
  });

  it('distinguishes web preview builds from native desktop builds', () => {
    expect(getPlatformDisplayLabel({ platform: 'MacIntel', isWebShim: true })).toBe(
      'Web (macOS)',
    );
    expect(getPlatformDisplayLabel({ platform: '', userAgent: '', isWebShim: true })).toBe('Web');
    expect(getPlatformDisplayLabel({ platform: '', userAgent: '', isWebShim: false })).toBe(
      'Desktop',
    );
  });
});
