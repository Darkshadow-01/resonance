import { describe, it, expect } from 'vitest';
import type { QueuedTrackDto, QueueState } from '../../services/types';
import { QueueManager, type QueuedTrack, type RepeatMode } from '../queue_manager';

function dto(id: string): QueuedTrackDto {
  return {
    id,
    title: `Track ${id}`,
    artist: 'Artist',
    duration: 180,
    cover_art: null,
    starred: null,
  };
}

function queued(id: string): QueuedTrack {
  return {
    id,
    url: `http://stream/${id}`,
    title: `Track ${id}`,
    artist: 'Artist',
    duration: 180,
    cover_art: null,
    starred: null,
  };
}

describe('Queue persistence round-trip', () => {
  it('serializes and restores queue state', () => {
    const qm = new QueueManager();
    qm.playTrack(queued('2'), [queued('1'), queued('2'), queued('3')]);
    qm.shuffle = true;
    qm.repeat = 'all';

    const serialized: QueueState = {
      tracks: qm.queue.map((t) => ({
        id: t.id,
        title: t.title,
        artist: t.artist,
        duration: t.duration,
        cover_art: t.cover_art,
        starred: t.starred,
      })),
      index: qm.currentIndex,
      shuffle: qm.shuffle,
      repeat_mode: qm.repeat,
    };

    // Simulate restore (urls re-resolved by PlaybackRouter in real path)
    const restored = new QueueManager();
    restored.queue = serialized.tracks.map((t) => ({
      id: t.id,
      url: `http://stream/${t.id}`,
      title: t.title,
      artist: t.artist,
      duration: t.duration,
      cover_art: t.cover_art,
      starred: t.starred,
    }));
    restored.currentIndex = serialized.index;
    restored.shuffle = serialized.shuffle;
    restored.repeat = serialized.repeat_mode as RepeatMode;

    expect(restored.queue).toHaveLength(3);
    expect(restored.currentIndex).toBe(qm.currentIndex);
    expect(restored.shuffle).toBe(true);
    expect(restored.repeat).toBe('all');
    expect(restored.currentTrack?.id).toBe(qm.currentTrack?.id);
  });

  it('filters out tracks with missing id', () => {
    const input: QueuedTrackDto[] = [
      dto('1'),
      { id: '', title: '', artist: '', duration: 0, cover_art: null, starred: null },
      dto('3'),
    ];

    const filtered = input
      .filter((t) => t.id)
      .map((t) => ({
        id: t.id,
        url: `http://stream/${t.id}`,
        title: t.title,
        artist: t.artist,
        duration: t.duration,
        cover_art: t.cover_art,
        starred: t.starred,
      }));

    expect(filtered).toHaveLength(2);
    expect(filtered.map((t) => t.id)).toEqual(['1', '3']);
  });

  it('clamps index to valid range', () => {
    const tracks = [dto('1'), dto('2')];
    const savedIndex = 5;
    const clampedIndex = Math.min(Math.max(savedIndex, 0), tracks.length - 1);
    expect(clampedIndex).toBe(1);
  });

  it('returns empty for empty track list', () => {
    const state: QueueState = {
      tracks: [],
      index: 0,
      shuffle: false,
      repeat_mode: 'off',
    };

    const validTracks = state.tracks.filter((t) => t.id);
    expect(validTracks).toHaveLength(0);
  });

  it('handles malformed repeat_mode gracefully', () => {
    const qm = new QueueManager();
    qm.queue = [queued('1')];
    qm.currentIndex = 0;
    qm.repeat = 'off';

    // Simulate restoring with an unknown repeat_mode
    const invalidRepeat = 'invalid' as RepeatMode;
    qm.repeat = invalidRepeat;

    // QueueManager should still function
    expect(qm.currentTrack?.id).toBe('1');
  });
});

describe('Stale queue pruning (TS-side logic)', () => {
  function simulatePrune(tracks: QueuedTrackDto[], validIds: Set<string>): QueuedTrackDto[] {
    return tracks.filter((t) => validIds.has(t.id));
  }

  it('keeps tracks whose IDs are in the valid set', () => {
    const tracks = [dto('1'), dto('2'), dto('3')];
    const validIds = new Set(['1', '2', '3']);
    const pruned = simulatePrune(tracks, validIds);
    expect(pruned).toHaveLength(3);
    expect(pruned.map((t) => t.id)).toEqual(['1', '2', '3']);
  });

  it('removes stale tracks not in the valid set', () => {
    const tracks = [dto('1'), dto('2'), dto('3')];
    const validIds = new Set(['1', '3']);
    const pruned = simulatePrune(tracks, validIds);
    expect(pruned).toHaveLength(2);
    expect(pruned.map((t) => t.id)).toEqual(['1', '3']);
  });

  it('returns empty array when all tracks are stale', () => {
    const tracks = [dto('1'), dto('2')];
    const validIds = new Set<string>();
    const pruned = simulatePrune(tracks, validIds);
    expect(pruned).toHaveLength(0);
  });

  it('detects pruning changed the queue (original !== pruned)', () => {
    const original = JSON.stringify([dto('1'), dto('2'), dto('3')]);
    const tracks: QueuedTrackDto[] = JSON.parse(original);
    const validIds = new Set(['1', '3']);
    const pruned = simulatePrune(tracks, validIds);
    const prunedJson = JSON.stringify(pruned);
    expect(prunedJson).not.toBe(original);
  });

  it('detects no change when all tracks valid', () => {
    const original = JSON.stringify([dto('1'), dto('2')]);
    const tracks: QueuedTrackDto[] = JSON.parse(original);
    const validIds = new Set(['1', '2']);
    const pruned = simulatePrune(tracks, validIds);
    const prunedJson = JSON.stringify(pruned);
    expect(prunedJson).toBe(original);
  });
});
