import { describe, it, expect } from 'vitest';
import {
  computeGainFactor,
  engineReplayGain,
  NO_REPLAY_GAIN,
  type ReplayGainFields,
} from '../replaygain';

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

/**
 * Slice 19f-d-2 — the same tags read a second way, for the native engine.
 *
 * The engine takes dB *and* the peak rather than a collapsed linear factor, so
 * these tests are about two things: that the payload is what the Rust
 * `ReplayGainSettings` expects, and that neither consumer disagrees with the
 * other about *which tag* the mode selects.
 */
describe('engineReplayGain', () => {
  it('is the identity when the mode is off or the tags are missing', () => {
    for (const rg of [null, undefined, {}, { track_gain: null }]) {
      expect(engineReplayGain('track', rg)).toEqual(NO_REPLAY_GAIN);
      expect(engineReplayGain('album', rg)).toEqual(NO_REPLAY_GAIN);
    }
    expect(engineReplayGain('off', { track_gain: -6 })).toEqual(NO_REPLAY_GAIN);
  });

  it('takes dB and the peak from the track tags, with clip prevention on', () => {
    expect(
      engineReplayGain('track', { track_gain: -6.0206, track_peak: 0.8, album_gain: -1 }),
    ).toEqual({ gainDb: -6.0206, preampDb: 0, peak: 0.8, preventClip: true });
  });

  it('prefers the album tags in album mode and falls back to the track ones', () => {
    expect(
      engineReplayGain('album', {
        track_gain: -12,
        track_peak: 0.9,
        album_gain: -6.0206,
        album_peak: 0.7,
      }),
    ).toEqual({ gainDb: -6.0206, preampDb: 0, peak: 0.7, preventClip: true });

    // Album mode with no album tags: the track pair, not unity.
    expect(engineReplayGain('album', { track_gain: -6.0206, track_peak: 0.7 })).toEqual({
      gainDb: -6.0206,
      preampDb: 0,
      peak: 0.7,
      preventClip: true,
    });
  });

  it('treats a zero, negative or non-finite peak as no peak at all', () => {
    // A peak of 0 would otherwise be read as "anything clips", i.e. gain 0.
    for (const peak of [0, -0.5, Number.NaN, Number.POSITIVE_INFINITY]) {
      expect(engineReplayGain('track', { track_gain: 3, track_peak: peak }).peak).toBeNull();
    }
    // The same guard reaches the webview path, where it fixes a real hole: an
    // infinite peak clamped the factor to 1 / Infinity = 0 — silence.
    expect(
      computeGainFactor('track', { track_gain: -6.0206, track_peak: Number.POSITIVE_INFINITY }),
    ).toBeCloseTo(0.5, 3);
  });

  it('never mutates the shared identity', () => {
    engineReplayGain('track', { track_gain: 9 });
    expect(NO_REPLAY_GAIN).toEqual({ gainDb: 0, preampDb: 0, peak: null, preventClip: false });
  });

  it('agrees with computeGainFactor about which tag the mode selects', () => {
    // The anti-drift assertion. Where the factor is below 1 there is no HTML
    // clamp in the way, so the two must be the same number expressed twice.
    const cases: Array<[Parameters<typeof engineReplayGain>[0], ReplayGainFields]> = [
      ['track', { track_gain: -6.0206, track_peak: 0.9, album_gain: -1 }],
      ['album', { track_gain: -3, album_gain: -6.0206, album_peak: 0.95 }],
      ['album', { track_gain: -8.5 }],
    ];
    for (const [mode, rg] of cases) {
      const engine = engineReplayGain(mode, rg);
      expect(computeGainFactor(mode, rg)).toBeCloseTo(Math.pow(10, engine.gainDb / 20), 6);
    }
  });

  it('documents the one place the two paths differ: the HTML volume ceiling', () => {
    // +6 dB on a quiet track. The engine may boost to the clip ceiling
    // (gain 2.0, peak 0.4 → 0.8 ≤ 1); the element can only reach volume 1.0, so
    // it applies no boost at all. Pinned, not accidental.
    const rg = { track_gain: 6, track_peak: 0.4 };
    expect(computeGainFactor('track', rg)).toBe(1);
    expect(engineReplayGain('track', rg)).toEqual({
      gainDb: 6,
      preampDb: 0,
      peak: 0.4,
      preventClip: true,
    });
  });
});
