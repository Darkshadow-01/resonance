import { describe, it, expect, vi } from 'vitest';
import { hasPreviousEntry, handleBackClick } from '../navigation';

function makeEvent() {
  return { preventDefault: vi.fn() };
}

function makeHistory(length: number) {
  return { length, back: vi.fn() };
}

describe('hasPreviousEntry', () => {
  it('is false for a fresh document (nothing behind us)', () => {
    expect(hasPreviousEntry(makeHistory(1))).toBe(false);
  });

  it('is true once the tab holds more than the current entry', () => {
    expect(hasPreviousEntry(makeHistory(2))).toBe(true);
    expect(hasPreviousEntry(makeHistory(17))).toBe(true);
  });
});

describe('handleBackClick', () => {
  it('does not hijack the link when there is no history to return to', () => {
    const event = makeEvent();
    const history = makeHistory(1);

    const handled = handleBackClick(event, history);

    expect(handled).toBe(false);
    expect(event.preventDefault).not.toHaveBeenCalled();
    expect(history.back).not.toHaveBeenCalled();
  });

  it('uses browser history when a previous entry exists', () => {
    const event = makeEvent();
    const history = makeHistory(3);

    const handled = handleBackClick(event, history);

    expect(handled).toBe(true);
    expect(event.preventDefault).toHaveBeenCalledOnce();
    expect(history.back).toHaveBeenCalledOnce();
  });
});
