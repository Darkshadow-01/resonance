import { describe, expect, it } from 'vitest';
import fixture from '../../../../test-vectors/facet-conformance.json';
import { browseFacets, type DemoLibrary } from '../libraryFacets';
import type { AlbumRow, ArtistRow, BrowseFacetsParams, TrackRow } from '../types';

interface Case {
  description: string;
  params: Record<string, unknown>;
  unordered?: boolean;
  expected: {
    artists: string[];
    albums: string[];
    tracks: string[];
    has_more: { artists: boolean; albums: boolean; tracks: boolean };
  };
}

const seed = fixture.seed as {
  artists: ArtistRow[];
  albums: AlbumRow[];
  tracks: TrackRow[];
  downloads: { track_id: string; status: string }[];
};

const library: DemoLibrary = {
  artists: seed.artists,
  albums: seed.albums,
  tracks: seed.tracks,
  downloadedTrackIds: seed.downloads
    .filter((download) => download.status === 'completed')
    .map((download) => download.track_id),
};

describe('browseFacets conformance', () => {
  for (const testCase of fixture.cases as Case[]) {
    it(testCase.description, () => {
      const result = browseFacets(library, testCase.params as BrowseFacetsParams);
      const actual = {
        artists: result.artists.map((row) => row.id),
        albums: result.albums.map((row) => row.id),
        tracks: result.tracks.map((row) => row.id),
      };
      for (const section of ['artists', 'albums', 'tracks'] as const) {
        const expected = testCase.expected[section];
        if (testCase.unordered) {
          expect([...actual[section]].sort()).toEqual([...expected].sort());
        } else {
          expect(actual[section]).toEqual(expected);
        }
      }
      expect(result.has_more).toEqual(testCase.expected.has_more);
    });
  }
});
