// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';

const mockGoto = vi.hoisted(() => vi.fn());
vi.mock('$app/navigation', () => ({ goto: mockGoto }));

import { openNowPlaying, closeNowPlaying, restorePlayerFocus } from '../full_player';

let opener: HTMLButtonElement | undefined;

beforeEach(() => {
  // Module-scope trigger may leak from the previous test — clear it first.
  restorePlayerFocus();
  mockGoto.mockReset();
});

afterEach(() => {
  restorePlayerFocus();
  opener?.remove();
  opener = undefined;
});

function mountOpener(): HTMLButtonElement {
  opener = document.createElement('button');
  opener.textContent = 'Open full player';
  document.body.appendChild(opener);
  return opener;
}

describe('openNowPlaying', () => {
  it('pushes /now-playing and remembers the opener', () => {
    const el = mountOpener();
    openNowPlaying(el);

    expect(mockGoto).toHaveBeenCalledWith('/now-playing');

    // …and the remembered opener is the one focus returns to.
    el.focus();
    restorePlayerFocus();
    expect(document.activeElement).toBe(el);
  });
});

describe('closeNowPlaying', () => {
  it('pops history when an entry exists behind the player', () => {
    const fake = { length: 3, back: vi.fn() };
    closeNowPlaying(fake);

    expect(fake.back).toHaveBeenCalledTimes(1);
    expect(mockGoto).not.toHaveBeenCalled();
  });

  it('falls back to home on a cold-start deep link (no entry behind)', () => {
    const fake = { length: 1, back: vi.fn() };
    closeNowPlaying(fake);

    expect(fake.back).not.toHaveBeenCalled();
    expect(mockGoto).toHaveBeenCalledWith('/');
  });
});

describe('restorePlayerFocus', () => {
  it('restores focus to the opener and clears the memory (no double restore)', () => {
    const el = mountOpener();
    openNowPlaying(el);

    el.blur();
    restorePlayerFocus();
    expect(document.activeElement).toBe(el);

    // Cleared: a second call is a no-op instead of re-focusing later.
    (document.activeElement as HTMLElement | null)?.blur?.();
    restorePlayerFocus();
    expect(document.activeElement).not.toBe(el);
  });

  it('skips restore when the opener unmounted (queue cleared / logged out)', () => {
    const el = mountOpener();
    openNowPlaying(el);
    el.remove();

    expect(() => restorePlayerFocus()).not.toThrow();
    expect(document.activeElement).not.toBe(el);
  });
});
