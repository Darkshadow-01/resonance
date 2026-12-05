import { describe, expect, it } from 'vitest';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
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

/**
 * The step the first describe only claimed to make. "cross-checks the list
 * against the engine's own declarations" was false: both sides of that check
 * were this file, so any codec added to `ENGINE_DECODED_FORMATS` — Opus
 * included — would have passed. The fact belongs to the engine, so the check
 * reads it out of the engine's source: `DECODED_FORMATS` in
 * `src-tauri/src/audio/decode.rs`, next to the decoder that owns it. This is a
 * *repo* test, like the secure-storage pin: it is the only kind that can hold a
 * Rust constant and a TypeScript mirror in agreement without a build-time
 * generator. Fix the divergence, not the test.
 */
describe('the frontend mirror is checked against the engine, not itself', () => {
  const decodeRs = readFileSync(
    join(process.cwd(), 'src-tauri', 'core', 'src', 'audio', 'decode.rs'),
    'utf8',
  );

  /** Codec ids in the engine's `DECODED_FORMATS` array, in source order. */
  function engineDecodedFormats(): string[] {
    const block = decodeRs.match(/pub const DECODED_FORMATS: &\[&str\] = &\[([\s\S]*?)\];/);
    if (!block) {
      throw new Error(
        'DECODED_FORMATS not found in src-tauri/src/audio/decode.rs — the guard ' +
          'parses this exact declaration; update the parser with the declaration',
      );
    }
    return [...block[1]!.matchAll(/"([^"]+)"/g)].map((m) => m[1]!);
  }

  it('reads a non-empty declaration (a parse that matched nothing must not pass)', () => {
    expect(engineDecodedFormats().length).toBeGreaterThan(0);
  });

  it('declares exactly the codecs the engine declares, in the same order', () => {
    expect(engineDecodedFormats()).toEqual([...ENGINE_DECODED_FORMATS]);
  });

  it('keeps Opus out of both lists (the engine has no Opus decoder)', () => {
    expect(engineDecodedFormats()).not.toContain('opus');
    expect(ENGINE_DECODED_FORMATS).not.toContain('opus');
  });
});
