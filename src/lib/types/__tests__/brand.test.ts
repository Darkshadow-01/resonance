import { describe, expect, it } from 'vitest';
import {
  asAlbumId,
  asArtistId,
  asPlaylistId,
  asServerId,
  asTrackId,
  parseAlbumId,
  parseArtistId,
  parsePlaylistId,
  parseTrackId,
} from '../brand';
import { assertNever } from '../exhaustive';

describe('branded entity IDs', () => {
  it('constructs branded IDs from valid non-empty strings', () => {
    expect(asTrackId('tr-1')).toBe('tr-1');
    expect(asAlbumId('al-1')).toBe('al-1');
    expect(asArtistId('ar-1')).toBe('ar-1');
    expect(asPlaylistId('pl-1')).toBe('pl-1');
    expect(asServerId('srv-1')).toBe('srv-1');
  });

  it('throws on blank IDs in strict constructors', () => {
    expect(() => asTrackId('')).toThrow(RangeError);
    expect(() => asAlbumId('   ')).toThrow(RangeError);
    expect(() => asArtistId('')).toThrow(RangeError);
    expect(() => asPlaylistId('')).toThrow(RangeError);
    expect(() => asServerId('')).toThrow(RangeError);
  });

  it('returns null from safe parsers on missing or blank values', () => {
    expect(parseTrackId(null)).toBeNull();
    expect(parseTrackId(undefined)).toBeNull();
    expect(parseTrackId('  ')).toBeNull();
    expect(parseAlbumId('al-9')).toBe('al-9');
    expect(parseArtistId('')).toBeNull();
    expect(parsePlaylistId('pl-2')).toBe('pl-2');
  });
});

describe('assertNever', () => {
  it('throws an explicit message if called at runtime', () => {
    const rogue = { kind: 'unexpected' } as unknown as never;
    expect(() => assertNever(rogue)).toThrow(/Unhandled discriminated union variant/);
    expect(() => assertNever(rogue, 'bad state')).toThrow('bad state');
  });
});
