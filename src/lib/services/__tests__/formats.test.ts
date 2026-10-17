import { describe, expect, it } from 'vitest';
import {
  ADVERTISED_CODECS,
  ADVERTISED_FORMATS,
  ENGINE_DECODED_FORMATS,
  formatBadges,
  formatProse,
  isEngineDecodedFormat,
} from '../formats';

/**
 * The regression these tests exist for: the landing page advertised **Opus**
 * while the shipped engine (symphonia 0.5.5) has no Opus decoder, so an Opus
 * track in a real library failed with "This format isn't supported" after the
 * copy had promised otherwise. Advertised formats are now a typed subset of the
 * engine's decoded set, and these tests pin that property.
 */
describe('advertised formats are a subset of what the engine decodes', () => {
  it('never advertises a codec the engine does not claim', () => {
    for (const codec of ADVERTISED_CODECS) {
      expect(ENGINE_DECODED_FORMATS).toContain(codec);
    }
  });

  it('does not advertise Opus (the engine has no Opus decoder)', () => {
    expect(ENGINE_DECODED_FORMATS).not.toContain('opus');
    expect(ADVERTISED_CODECS).not.toContain('opus');
    expect(ADVERTISED_FORMATS.join(' ')).not.toMatch(/opus/i);
  });

  it('exposes one label per advertised codec', () => {
    expect(ADVERTISED_FORMATS).toHaveLength(ADVERTISED_CODECS.length);
    expect(ADVERTISED_FORMATS.every((label) => label.length > 0)).toBe(true);
  });

  it('recognises engine formats by id', () => {
    expect(isEngineDecodedFormat('flac')).toBe(true);
    expect(isEngineDecodedFormat('opus')).toBe(false);
    expect(isEngineDecodedFormat('nope')).toBe(false);
  });
});

describe('prose and badge formatting', () => {
  it('joins badges with a middle dot', () => {
    expect(formatBadges()).toBe(ADVERTISED_FORMATS.join(' · '));
    expect(formatBadges()).toContain('FLAC');
  });

  it('joins prose with commas and a terminal "or"', () => {
    const prose = formatProse();
    expect(prose).toMatch(/ or /);
    expect(prose).toContain(ADVERTISED_FORMATS[0]);
    expect(prose).toContain(ADVERTISED_FORMATS[ADVERTISED_FORMATS.length - 1]);
  });
});
