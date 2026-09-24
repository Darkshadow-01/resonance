import { describe, it, expect } from 'vitest';
import { computeGainFactor } from '../replaygain';

describe('computeGainFactor', () => {
  it('returns unity when mode is off', () => {
    expect(computeGainFactor('off', { track_gain: -6 })).toBe(1);
  });

  it('returns unity when gain missing', () => {
    expect(computeGainFactor('track', {})).toBe(1);
    expect(computeGainFactor('track', null)).toBe(1);
  });

  it('converts negative dB to linear factor', () => {
    // -6.02 dB ≈ 0.5
    const f = computeGainFactor('track', { track_gain: -6.0206 });
    expect(f).toBeCloseTo(0.5, 3);
  });

  it('clamps boost with peak', () => {
    // +6 dB would be ~2.0, but peak 0.6 limits to 1/0.6 ≈ 1.667, then HTML5 clamp to 1
    const f = computeGainFactor('track', { track_gain: 6, track_peak: 0.6 });
    expect(f).toBe(1);
  });

  it('uses album gain in album mode', () => {
    const f = computeGainFactor('album', { track_gain: -12, album_gain: -6.0206 });
    expect(f).toBeCloseTo(0.5, 3);
  });

  it('falls back to track gain when album gain missing', () => {
    const f = computeGainFactor('album', { track_gain: -6.0206 });
    expect(f).toBeCloseTo(0.5, 3);
  });
});
