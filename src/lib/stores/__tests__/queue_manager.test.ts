import { describe, it, expect, beforeEach, vi } from 'vitest';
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

  describe('moveTrack', () => {
    it('moves a track forward', () => {
      const tracks = [track('1'), track('2'), track('3')];
      qm.playTrack(track('1'), tracks);
      qm.moveTrack(0, 2);
      expect(qm.queue.map((t) => t.id)).toEqual(['2', '3', '1']);
    });

    it('moves a track backward', () => {
      const tracks = [track('1'), track('2'), track('3')];
      qm.playTrack(track('1'), tracks);
      qm.moveTrack(2, 0);
      expect(qm.queue.map((t) => t.id)).toEqual(['3', '1', '2']);
    });

    it('is a no-op when fromIndex equals toIndex', () => {
      const tracks = [track('1'), track('2'), track('3')];
      qm.playTrack(track('1'), tracks);
      qm.moveTrack(1, 1);
      expect(qm.queue.map((t) => t.id)).toEqual(['1', '2', '3']);
    });

    it('is a no-op for out-of-bounds indices', () => {
      const tracks = [track('1'), track('2')];
      qm.playTrack(track('1'), tracks);
      qm.moveTrack(0, 5);
      qm.moveTrack(5, 0);
      expect(qm.queue.map((t) => t.id)).toEqual(['1', '2']);
    });

    it('adjusts currentIndex when moving the current track', () => {
      const tracks = [track('1'), track('2'), track('3')];
      qm.playTrack(track('2'), tracks);
      qm.moveTrack(1, 0);
      expect(qm.currentIndex).toBe(0);
      expect(qm.currentTrack?.id).toBe('2');
    });

    it('adjusts currentIndex when moving a track before current to after', () => {
      const tracks = [track('1'), track('2'), track('3'), track('4')];
      qm.playTrack(track('3'), tracks);
      qm.moveTrack(0, 2);
      expect(qm.currentIndex).toBe(1);
      expect(qm.currentTrack?.id).toBe('3');
    });

    it('adjusts currentIndex when moving a track after current to before', () => {
      const tracks = [track('1'), track('2'), track('3'), track('4')];
      qm.playTrack(track('1'), tracks);
      qm.moveTrack(3, 0);
      expect(qm.currentIndex).toBe(1);
      expect(qm.currentTrack?.id).toBe('1');
    });

    it('fires onChange', () => {
      const cb = vi.fn();
      qm.playTrack(track('1'), [track('1'), track('2')]);
      qm.onChange(cb);
      qm.moveTrack(0, 1);
      expect(cb).toHaveBeenCalledTimes(1);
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

  describe('onChange', () => {
    it('fires on playTrack', () => {
      const cb = vi.fn();
      qm.onChange(cb);
      qm.playTrack(track('1'), [track('1')]);
      expect(cb).toHaveBeenCalledTimes(1);
    });

    it('fires on toggleShuffle', () => {
      const cb = vi.fn();
      qm.playTrack(track('1'), [track('1')]);
      qm.onChange(cb);
      qm.toggleShuffle();
      expect(cb).toHaveBeenCalledTimes(1);
    });

    it('fires on toggleRepeat', () => {
      const cb = vi.fn();
      qm.onChange(cb);
      qm.toggleRepeat();
      expect(cb).toHaveBeenCalledTimes(1);
    });

    it('fires on removeFromQueue', () => {
      const cb = vi.fn();
      qm.playTrack(track('1'), [track('1'), track('2')]);
      qm.onChange(cb);
      qm.removeFromQueue(1);
      expect(cb).toHaveBeenCalledTimes(1);
    });

    it('does not fire on next/prev (navigation, not mutation)', () => {
      const cb = vi.fn();
      qm.playTrack(track('1'), [track('1'), track('2')]);
      qm.onChange(cb);
      qm.next();
      qm.prev();
      expect(cb).not.toHaveBeenCalled();
    });
  });

  describe('addToQueue', () => {
    it('appends a track to an existing queue', () => {
      qm.playTrack(track('1'), [track('1'), track('2')]);
      qm.addToQueue(track('3'));
      expect(qm.queue).toHaveLength(3);
      expect(qm.queue[2]?.id).toBe('3');
    });

    it('appends to an empty queue without crashing', () => {
      qm.addToQueue(track('1'));
      expect(qm.queue).toHaveLength(1);
      expect(qm.currentIndex).toBe(-1);
    });

    it('allows duplicate tracks', () => {
      qm.playTrack(track('1'), [track('1')]);
      qm.addToQueue(track('1'));
      expect(qm.queue).toHaveLength(2);
      expect(qm.queue[0]?.id).toBe('1');
      expect(qm.queue[1]?.id).toBe('1');
    });

    it('does not change currentIndex', () => {
      qm.playTrack(track('2'), [track('1'), track('2')]);
      qm.addToQueue(track('3'));
      expect(qm.currentIndex).toBe(1);
      expect(qm.currentTrack?.id).toBe('2');
    });

    it('fires onChange', () => {
      const cb = vi.fn();
      qm.onChange(cb);
      qm.addToQueue(track('1'));
      expect(cb).toHaveBeenCalledTimes(1);
    });
  });

  describe('jumpTo', () => {
    it('jumps to the specified index', () => {
      qm.playTrack(track('1'), [track('1'), track('2'), track('3')]);
      const result = qm.jumpTo(2);
      expect(result?.id).toBe('3');
      expect(qm.currentIndex).toBe(2);
    });

    it('returns null for out-of-bounds index', () => {
      qm.playTrack(track('1'), [track('1')]);
      const result = qm.jumpTo(5);
      expect(result).toBeNull();
      expect(qm.currentIndex).toBe(0);
    });

    it('returns null for negative index', () => {
      qm.playTrack(track('1'), [track('1')]);
      const result = qm.jumpTo(-1);
      expect(result).toBeNull();
    });

    it('fires onChange', () => {
      const cb = vi.fn();
      qm.playTrack(track('1'), [track('1'), track('2')]);
      qm.onChange(cb);
      qm.jumpTo(1);
      expect(cb).toHaveBeenCalledTimes(1);
    });
  });

  describe('clear', () => {
    it('empties the queue', () => {
      qm.playTrack(track('1'), [track('1'), track('2'), track('3')]);
      qm.clear();
      expect(qm.queue).toHaveLength(0);
    });

    it('resets currentIndex to -1', () => {
      qm.playTrack(track('1'), [track('1'), track('2')]);
      qm.clear();
      expect(qm.currentIndex).toBe(-1);
    });

    it('currentTrack returns null after clear', () => {
      qm.playTrack(track('1'), [track('1')]);
      qm.clear();
      expect(qm.currentTrack).toBeNull();
    });

    it('fires onChange', () => {
      const cb = vi.fn();
      qm.playTrack(track('1'), [track('1')]);
      qm.onChange(cb);
      qm.clear();
      expect(cb).toHaveBeenCalledTimes(1);
    });
  });

  describe('restore', () => {
    it('loads queue, index, shuffle, repeat', () => {
      qm.restore([track('1'), track('2'), track('3')], 2, true, 'all');
      expect(qm.queue).toHaveLength(3);
      expect(qm.currentIndex).toBe(2);
      expect(qm.shuffle).toBe(true);
      expect(qm.repeat).toBe('all');
    });

    it('clamps out-of-range index', () => {
      qm.restore([track('1'), track('2')], 99, false, 'off');
      expect(qm.currentIndex).toBe(1);
      qm.restore([track('1')], -5, false, 'off');
      expect(qm.currentIndex).toBe(0);
    });

    it('handles empty track list', () => {
      qm.restore([], 0, false, 'off');
      expect(qm.currentIndex).toBe(-1);
      expect(qm.currentTrack).toBeNull();
    });

    it('shuffle-off after restore does not wipe queue (regression)', () => {
      qm.restore([track('1'), track('2'), track('3')], 0, true, 'off');
      qm.toggleShuffle();
      expect(qm.shuffle).toBe(false);
      expect(qm.queue.map((t) => t.id)).toEqual(['1', '2', '3']);
    });

    it('fires onChange', () => {
      const cb = vi.fn();
      qm.onChange(cb);
      qm.restore([track('1')], 0, false, 'off');
      expect(cb).toHaveBeenCalledTimes(1);
    });
  });
});
