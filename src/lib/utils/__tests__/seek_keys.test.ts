import { describe, it, expect, vi } from 'vitest';
import { applySeekKeys } from '../seek_keys';

const key = (k: string) => ({ key: k }) as KeyboardEvent;

describe('applySeekKeys', () => {
  it('moves ±5s on the arrows and ±10s on the Page keys', () => {
    const seek = vi.fn();
    expect(applySeekKeys(key('ArrowRight'), seek, 60, 300)).toBe(true);
    expect(seek).toHaveBeenLastCalledWith(65);

    expect(applySeekKeys(key('ArrowUp'), seek, 60, 300)).toBe(true);
    expect(seek).toHaveBeenLastCalledWith(65);

    expect(applySeekKeys(key('ArrowLeft'), seek, 60, 300)).toBe(true);
    expect(seek).toHaveBeenLastCalledWith(55);

    expect(applySeekKeys(key('ArrowDown'), seek, 60, 300)).toBe(true);
    expect(seek).toHaveBeenLastCalledWith(55);

    expect(applySeekKeys(key('PageUp'), seek, 60, 300)).toBe(true);
    expect(seek).toHaveBeenLastCalledWith(70);

    expect(applySeekKeys(key('PageDown'), seek, 60, 300)).toBe(true);
    expect(seek).toHaveBeenLastCalledWith(50);
  });

  it('Home jumps to the start and End to the finish (0% / 100%)', () => {
    const seek = vi.fn();
    applySeekKeys(key('Home'), seek, 60, 300);
    expect(seek).toHaveBeenLastCalledWith(0);

    applySeekKeys(key('End'), seek, 60, 300);
    expect(seek).toHaveBeenLastCalledWith(300);
  });

  it('clamps to the track instead of seeking past either end', () => {
    const seek = vi.fn();
    applySeekKeys(key('ArrowRight'), seek, 299, 300);
    expect(seek).toHaveBeenLastCalledWith(300);

    applySeekKeys(key('PageDown'), seek, 4, 300);
    expect(seek).toHaveBeenLastCalledWith(0);

    applySeekKeys(key('ArrowLeft'), seek, 0, 300);
    expect(seek).toHaveBeenLastCalledWith(0);
  });

  it('leaves every other key alone so the caller does not swallow it', () => {
    const seek = vi.fn();
    expect(applySeekKeys(key('Tab'), seek, 60, 300)).toBe(false);
    expect(applySeekKeys(key(' '), seek, 60, 300)).toBe(false);
    expect(applySeekKeys(key('a'), seek, 60, 300)).toBe(false);
    expect(seek).not.toHaveBeenCalled();
  });

  it('does not seek when the track has no usable duration', () => {
    const seek = vi.fn();
    expect(applySeekKeys(key('End'), seek, 60, Number.NaN)).toBe(false);
    expect(seek).not.toHaveBeenCalled();
  });
});
