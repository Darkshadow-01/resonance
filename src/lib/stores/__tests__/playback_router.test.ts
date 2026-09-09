import { describe, it, expect } from 'vitest';
import { PlaybackRouter, type AuthLike, type DownloadsLike } from '../playback_router';
import type { TrackRow } from '../../services/types';

function fakeAuth(overrides: Partial<AuthLike> = {}): AuthLike {
  return {
    serverUrl: 'http://localhost:4533',
    username: 'admin',
    token: 'abc123',
    salt: 'salt99',
    ...overrides,
  };
}

function fakeDownloads(overrides: Partial<DownloadsLike> = {}): DownloadsLike {
  return {
    getFilePath: () => null,
    ...overrides,
  };
}

function fakeTrack(overrides: Partial<TrackRow> = {}): TrackRow {
  return {
    id: 'tr-1',
    title: 'Song',
    album: 'Album',
    artist: 'Artist',
    track: 1,
    year: 2024,
    genre: 'Rock',
    cover_art: null,
    size: 1024,
    duration: 180,
    bit_rate: 320,
    path: null,
    album_id: 'al-1',
    artist_id: 'ar-1',
    starred: null,
    ...overrides,
  };
}

describe('PlaybackRouter', () => {
  describe('buildStreamUrl', () => {
    it('builds a valid Subsonic stream URL', () => {
      const router = new PlaybackRouter(fakeAuth(), fakeDownloads());
      const url = router.buildStreamUrl('tr-1');
      expect(url).toContain('http://localhost:4533/rest/stream');
      expect(url).toContain('id=tr-1');
      expect(url).toContain('u=admin');
      expect(url).toContain('t=abc123');
      expect(url).toContain('s=salt99');
    });

    it('returns empty string when token is missing', () => {
      const router = new PlaybackRouter(fakeAuth({ token: '' }), fakeDownloads());
      expect(router.buildStreamUrl('tr-1')).toBe('');
    });

    it('returns empty string when serverUrl is missing', () => {
      const router = new PlaybackRouter(fakeAuth({ serverUrl: '' }), fakeDownloads());
      expect(router.buildStreamUrl('tr-1')).toBe('');
    });
  });

  describe('resolveSource', () => {
    it('returns local file path when track is downloaded', async () => {
      const downloads = fakeDownloads({
        getFilePath: (id) => (id === 'tr-1' ? '/downloads/tr-1.mp3' : null),
      });
      const router = new PlaybackRouter(fakeAuth(), downloads);
      const result = await router.resolveSource(fakeTrack());
      expect(result).toEqual({ url: 'file:///downloads/tr-1.mp3', isLocal: true });
    });

    it('returns stream URL when track is not downloaded', async () => {
      const router = new PlaybackRouter(fakeAuth(), fakeDownloads());
      const result = await router.resolveSource(fakeTrack());
      expect(result.isLocal).toBe(false);
      expect(result.url).toContain('rest/stream');
    });
  });

  describe('toQueuedTrack', () => {
    it('maps TrackRow to QueuedTrack', () => {
      const router = new PlaybackRouter(fakeAuth(), fakeDownloads());
      const qt = router.toQueuedTrack(fakeTrack());
      expect(qt.id).toBe('tr-1');
      expect(qt.title).toBe('Song');
      expect(qt.artist).toBe('Artist');
      expect(qt.url).toContain('rest/stream');
    });

    it('defaults artist to empty string when null', () => {
      const router = new PlaybackRouter(fakeAuth(), fakeDownloads());
      const qt = router.toQueuedTrack(fakeTrack({ artist: null }));
      expect(qt.artist).toBe('');
    });
  });
});
