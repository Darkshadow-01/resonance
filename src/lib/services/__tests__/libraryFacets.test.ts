import { describe, expect, it } from 'vitest';
import { browseFacets, type DemoLibrary } from '../libraryFacets';

function makeFixture(): DemoLibrary {
  return {
    artists: [{ id: 'ar-1', name: 'Aurora Vale', album_count: 1, cover_art: null, starred: null }],
    albums: [
      {
        id: 'al-1',
        name: 'Tidal Rooms',
        artist: 'Aurora Vale',
        artist_id: 'ar-1',
        song_count: 3,
        duration: 600,
        created: '2025-01-01T00:00:00Z',
        cover_art: null,
        year: 2024,
        genre: 'Electronic',
        starred: null,
      },
    ],
    tracks: [
      {
        id: 'tr-path',
        title: 'By Path',
        album: 'Tidal Rooms',
        artist: 'Aurora Vale',
        track: 1,
        year: 2024,
        genre: 'Electronic',
        cover_art: null,
        size: 1000,
        duration: 200,
        bit_rate: 960,
        path: '/music/01.flac',
        album_id: 'al-1',
        artist_id: 'ar-1',
        starred: null,
      },
      {
        id: 'tr-suffix',
        title: 'By Suffix',
        album: 'Tidal Rooms',
        artist: 'Aurora Vale',
        track: 2,
        year: 2024,
        genre: 'Electronic',
        cover_art: null,
        size: 1000,
        duration: 200,
        bit_rate: 1411,
        path: null,
        suffix: 'ALAC',
        album_id: 'al-1',
        artist_id: 'ar-1',
        starred: null,
      },
      {
        id: 'tr-depth',
        title: 'By Depth',
        album: 'Tidal Rooms',
        artist: 'Aurora Vale',
        track: 3,
        year: 2024,
        genre: 'Electronic',
        cover_art: null,
        size: 1000,
        duration: 200,
        bit_rate: 2800,
        path: '/music/03.bin',
        bit_depth: 24,
        sampling_rate: 96000,
        album_id: 'al-1',
        artist_id: 'ar-1',
        starred: null,
      },
      {
        id: 'tr-opus',
        title: 'Lossy Opus',
        album: 'Tidal Rooms',
        artist: 'Aurora Vale',
        track: 4,
        year: 2024,
        genre: 'Electronic',
        cover_art: null,
        size: 500,
        duration: 200,
        bit_rate: 160,
        path: '/music/04.opus',
        suffix: 'opus',
        album_id: 'al-1',
        artist_id: 'ar-1',
        starred: null,
      },
    ],
    downloadedTrackIds: ['tr-suffix'],
  };
}

describe('browseFacets', () => {
  it('detects lossless tracks via path extension, OpenSubsonic suffix, or >16-bit depth', () => {
    const res = browseFacets(makeFixture(), { losslessOnly: true });
    expect(res.tracks.map((t) => t.id)).toEqual(['tr-path', 'tr-suffix', 'tr-depth']);
  });

  it('filters downloaded tracks accurately', () => {
    const res = browseFacets(makeFixture(), { downloadedOnly: true });
    expect(res.tracks.map((t) => t.id)).toEqual(['tr-suffix']);
  });
});
