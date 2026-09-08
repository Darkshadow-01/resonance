import { describe, it, expect, beforeEach } from 'vitest';
import { QueueManager, type QueuedTrack } from '../queue_manager';

function track(id: string, title?: string): QueuedTrack {
  return {
    id,
    url: `http://stream/${id}`,
    title: title ?? `Track ${id}`,
    artist: 'Artist',
    duration: 180,
    cover_art: null,
    starred: null,
  };
}

describe('QueueManager', () => {
  let qm: QueueManager;

  beforeEach(() => {
    qm = new QueueManager();
  });

  describe('playTrack', () => {
    it('sets the queue and finds the track', () => {
      const tracks = [track('1'), track('2'), track('3')];
      qm.playTrack(track('2'), tracks);
      expect(qm.queue).toHaveLength(3);
      expect(qm.currentTrack?.id).toBe('2');
    });

    it('falls back to index 0 if track not found', () => {
      const tracks = [track('1'), track('2')];
      qm.playTrack(track('99'), tracks);
      expect(qm.currentIndex).toBe(0);
    });

    it('handles empty queue', () => {
      qm.playTrack(track('1'), []);
      expect(qm.currentIndex).toBe(-1);
      expect(qm.currentTrack).toBeNull();
    });
  });

  describe('next', () => {
    it('returns the next track', () => {
      const tracks = [track('1'), track('2'), track('3')];
      qm.playTrack(track('1'), tracks);
      const next = qm.next();
      expect(next?.id).toBe('2');
    });

    it('returns null at end of queue', () => {
      const tracks = [track('1'), track('2')];
      qm.playTrack(track('2'), tracks);
      expect(qm.next()).toBeNull();
    });

    it('returns null on empty queue', () => {
      expect(qm.next()).toBeNull();
    });

    it('wraps around with repeat all', () => {
      qm.repeat = 'all';
      const tracks = [track('1'), track('2')];
      qm.playTrack(track('2'), tracks);
      const next = qm.next();
      expect(next?.id).toBe('1');
    });

    it('returns same track with repeat one', () => {
      qm.repeat = 'one';
      const tracks = [track('1'), track('2')];
      qm.playTrack(track('1'), tracks);
      const next = qm.next();
      expect(next?.id).toBe('1');
    });
  });

  describe('prev', () => {
    it('returns the previous track', () => {
      const tracks = [track('1'), track('2'), track('3')];
      qm.playTrack(track('2'), tracks);
      const prev = qm.prev();
      expect(prev?.id).toBe('1');
    });

    it('returns current track at index 0', () => {
      const tracks = [track('1'), track('2')];
      qm.playTrack(track('1'), tracks);
      const prev = qm.prev();
      expect(prev?.id).toBe('1');
    });

    it('returns null on empty queue', () => {
      expect(qm.prev()).toBeNull();
    });
  });

  describe('toggleShuffle', () => {
    it('enables shuffle and keeps current track at position 0', () => {
      const tracks = [track('1'), track('2'), track('3'), track('4')];
      qm.playTrack(track('2'), tracks);
      qm.toggleShuffle();
      expect(qm.shuffle).toBe(true);
      expect(qm.queue[0]?.id).toBe('2');
      expect(qm.currentIndex).toBe(0);
    });

    it('disables shuffle and restores original order', () => {
      const tracks = [track('1'), track('2'), track('3')];
      qm.playTrack(track('1'), tracks);
      qm.toggleShuffle();
      qm.toggleShuffle();
      expect(qm.shuffle).toBe(false);
      expect(qm.queue.map((t) => t.id)).toEqual(['1', '2', '3']);
    });

    it('preserves current track through shuffle toggle cycle', () => {
      const tracks = [track('1'), track('2'), track('3')];
      qm.playTrack(track('2'), tracks);
      qm.toggleShuffle();
      qm.toggleShuffle();
      expect(qm.currentTrack?.id).toBe('2');
    });
  });

  describe('toggleRepeat', () => {
    it('cycles off -> all -> one -> off', () => {
      expect(qm.repeat).toBe('off');
      qm.toggleRepeat();
      expect(qm.repeat).toBe('all');
      qm.toggleRepeat();
      expect(qm.repeat).toBe('one');
      qm.toggleRepeat();
      expect(qm.repeat).toBe('off');
    });
  });

  describe('addToQueue', () => {
    it('appends a track to the queue', () => {
      const tracks = [track('1')];
      qm.playTrack(track('1'), tracks);
      qm.addToQueue(track('2'));
      expect(qm.queue).toHaveLength(2);
      expect(qm.queue[1]?.id).toBe('2');
    });

    it('sets currentIndex when queue was empty', () => {
      qm.addToQueue(track('1'));
      expect(qm.currentIndex).toBe(0);
    });
  });

  describe('removeFromQueue', () => {
    it('removes a track by index', () => {
      const tracks = [track('1'), track('2'), track('3')];
      qm.playTrack(track('1'), tracks);
      qm.removeFromQueue(1);
      expect(qm.queue).toHaveLength(2);
      expect(qm.queue.map((t) => t.id)).toEqual(['1', '3']);
    });

    it('adjusts currentIndex when removing before current', () => {
      const tracks = [track('1'), track('2'), track('3')];
      qm.playTrack(track('3'), tracks);
      qm.removeFromQueue(0);
      expect(qm.currentIndex).toBe(1);
    });

    it('does nothing for out-of-bounds index', () => {
      const tracks = [track('1')];
      qm.playTrack(track('1'), tracks);
      qm.removeFromQueue(5);
      expect(qm.queue).toHaveLength(1);
    });
  });

  describe('reorderQueue', () => {
    it('moves a track from one position to another', () => {
      const tracks = [track('1'), track('2'), track('3')];
      qm.playTrack(track('1'), tracks);
      qm.reorderQueue(0, 2);
      expect(qm.queue.map((t) => t.id)).toEqual(['2', '3', '1']);
    });

    it('adjusts currentIndex when moving the current track', () => {
      const tracks = [track('1'), track('2'), track('3')];
      qm.playTrack(track('1'), tracks);
      qm.reorderQueue(0, 2);
      expect(qm.currentIndex).toBe(2);
    });

    it('does nothing for out-of-bounds indices', () => {
      const tracks = [track('1'), track('2')];
      qm.playTrack(track('1'), tracks);
      qm.reorderQueue(0, 5);
      expect(qm.queue.map((t) => t.id)).toEqual(['1', '2']);
    });
  });

  describe('currentTrack', () => {
    it('returns null when queue is empty', () => {
      expect(qm.currentTrack).toBeNull();
    });

    it('returns null when currentIndex is -1', () => {
      qm.queue = [track('1')];
      qm.currentIndex = -1;
      expect(qm.currentTrack).toBeNull();
    });
  });
});
