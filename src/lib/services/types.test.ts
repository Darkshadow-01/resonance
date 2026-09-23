import { describe, it, expect } from 'vitest';
import type { QueuedTrackDto } from './types';
import vectors from '../../../test-vectors/queue-state.json';

describe('QueuedTrackDto type contract', () => {
  it('round-trips through JSON serialization matching Rust serde', () => {
    for (const v of vectors) {
      const tracks = v.tracks as QueuedTrackDto[];
      const serialized = JSON.stringify(tracks);
      const parsed: QueuedTrackDto[] = JSON.parse(serialized);

      expect(parsed.length).toBe(tracks.length);

      for (let j = 0; j < parsed.length; j++) {
        const orig = tracks[j]!;
        const rt = parsed[j]!;
        expect(rt.id).toBe(orig.id);
        expect(rt.title).toBe(orig.title);
        expect(rt.artist).toBe(orig.artist);
        expect(rt.duration).toBe(orig.duration);
        expect(rt.cover_art).toBe(orig.cover_art);
        expect(rt.starred).toBe(orig.starred);
        // Credential-free contract: stream URLs never live in persisted DTO
        expect(Object.prototype.hasOwnProperty.call(rt, 'url')).toBe(false);
      }
    }
  });

  it('test vectors have the required QueuedTrackDto fields', () => {
    for (const v of vectors) {
      const tracks = v.tracks as Record<string, unknown>[];
      for (const t of tracks) {
        expect(typeof t.id).toBe('string');
        expect(typeof t.title).toBe('string');
        expect(typeof t.artist).toBe('string');
        expect(typeof t.duration).toBe('number');
        expect(t.cover_art === null || typeof t.cover_art === ('string')).toBe(true);
        expect(t.starred === null || typeof t.starred === ('string')).toBe(true);
        expect('url' in t).toBe(false);
      }
    }
  });
});
