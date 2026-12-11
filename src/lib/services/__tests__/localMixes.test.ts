import { describe, expect, it } from 'vitest';
import * as localMixesModule from '../localMixes';
import { computeListeningStats, computeLocalMixes } from '../localMixes';
import type { PlayedTrackRow, TrackRow } from '../types';

function makeTrack(id: string, albumId: string): TrackRow {
  return {
    id,
    title: `Track ${id}`,
    album: `Album ${albumId}`,
    artist: 'Artist A',
    track: 1,
    year: 2024,
    genre: 'Electronic',
    cover_art: null,
    size: null,
    duration: 180,
    bit_rate: 960,
    path: `/music/${id}.flac`,
    album_id: albumId,
    artist_id: 'ar-1',
    starred: null,
  };
}

describe('localMixes service', () => {
  it('derives listening stats accurately from local play history', () => {
    const history: PlayedTrackRow[] = [
      {
        id: 't1',
        title: 'One',
        album: 'A',
        artist: 'Aurora',
        cover_art: null,
        duration: 240,
        play_count: 5,
        last_played_at: '2026-10-01 12:00:00',
      },
      {
        id: 't2',
        title: 'Two',
        album: 'B',
        artist: 'Harbor',
        cover_art: null,
        duration: 180,
        play_count: 2,
        last_played_at: '2026-10-01 11:00:00',
      },
    ];

    const stats = computeListeningStats(history);
    expect(stats.totalPlays).toBe(7);
    expect(stats.totalMinutes).toBe(Math.round((240 * 5 + 180 * 2) / 60));
    expect(stats.uniqueTracks).toBe(2);
    expect(stats.topArtists[0]).toEqual({ artist: 'Aurora', plays: 5 });
  });

  it('builds On Repeat, Deep Cuts, and Library Shuffle mixes without overlapping rules', () => {
    const tracks = [makeTrack('t1', 'a1'), makeTrack('t2', 'a1'), makeTrack('t3', 'a2')];
    const history: PlayedTrackRow[] = [
      {
        id: 't1',
        title: 'Track t1',
        album: 'Album a1',
        artist: 'Artist A',
        cover_art: null,
        duration: 180,
        play_count: 4,
        last_played_at: '2026-10-01 10:00:00',
      },
    ];
    const mixes = computeLocalMixes({
      libraryTracks: tracks,
      playHistory: history,
      starredTracks: [],
    });

    expect(mixes.map((m) => m.id)).toEqual(['on_repeat', 'forgotten_favorites', 'library_shuffle']);
    expect(mixes[0]?.tracks[0]?.id).toBe('t1');
    expect(mixes[1]?.tracks.map((t) => t.id)).toEqual(['t2', 't3']);
  });

  it('no longer exports client-side selectAlbumsForLocalMixes album-capping helper', () => {
    expect('selectAlbumsForLocalMixes' in localMixesModule).toBe(false);
  });
});
