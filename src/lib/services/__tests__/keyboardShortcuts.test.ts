// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';

const { mockTogglePlay, mockPlayNext, mockPlayPrevious, mockSetVolume, mockGoto } = vi.hoisted(
  () => ({
    mockTogglePlay: vi.fn(),
    mockPlayNext: vi.fn(),
    mockPlayPrevious: vi.fn(),
    mockSetVolume: vi.fn(),
    mockGoto: vi.fn(),
  }),
);

vi.mock('$lib/stores/player.svelte', () => ({
  player: {
    get volume() {
      return 0.5;
    },
    togglePlay: mockTogglePlay,
    playNext: mockPlayNext,
    playPrevious: mockPlayPrevious,
    setVolume: mockSetVolume,
  },
}));

vi.mock('$app/navigation', () => ({
  goto: (...args: unknown[]) => mockGoto(...args),
}));

import { initKeyboardShortcuts } from '../keyboardShortcuts';

function keyEvent(code: string, opts: Partial<KeyboardEventInit> = {}): KeyboardEvent {
  return new KeyboardEvent('keydown', { code, bubbles: true, ...opts });
}

let cleanup: (() => void) | undefined;

beforeEach(() => {
  vi.useFakeTimers();
  mockTogglePlay.mockClear();
  mockPlayNext.mockClear();
  mockPlayPrevious.mockClear();
  mockSetVolume.mockClear();
  mockGoto.mockClear();
  Object.defineProperty(document, 'activeElement', {
    value: null,
    writable: true,
    configurable: true,
  });
  cleanup = initKeyboardShortcuts();
});

afterEach(() => {
  cleanup?.();
  cleanup = undefined;
  vi.useRealTimers();
});

describe('keyboardShortcuts', () => {
  it('Space toggles play', () => {
    window.dispatchEvent(keyEvent('Space'));
    expect(mockTogglePlay).toHaveBeenCalled();
  });

  it('Shift+ArrowRight plays next', () => {
    window.dispatchEvent(keyEvent('ArrowRight', { shiftKey: true }));
    expect(mockPlayNext).toHaveBeenCalled();
  });

  it('Shift+ArrowLeft plays previous', () => {
    window.dispatchEvent(keyEvent('ArrowLeft', { shiftKey: true }));
    expect(mockPlayPrevious).toHaveBeenCalled();
  });

  it('ArrowUp increases volume', () => {
    window.dispatchEvent(keyEvent('ArrowUp'));
    expect(mockSetVolume).toHaveBeenCalledWith(0.55);
  });

  it('ArrowDown decreases volume', () => {
    window.dispatchEvent(keyEvent('ArrowDown'));
    expect(mockSetVolume).toHaveBeenCalledWith(0.45);
  });

  it('KeyM toggles mute (volume > 0 goes to 0)', () => {
    window.dispatchEvent(keyEvent('KeyM'));
    expect(mockSetVolume).toHaveBeenCalledWith(0);
  });

  it('g then l navigates to library', () => {
    window.dispatchEvent(keyEvent('KeyG'));
    window.dispatchEvent(keyEvent('KeyL'));
    expect(mockGoto).toHaveBeenCalledWith('/');
  });

  it('g sequence times out after 1 second', () => {
    window.dispatchEvent(keyEvent('KeyG'));
    vi.advanceTimersByTime(1001);
    window.dispatchEvent(keyEvent('KeyL'));
    expect(mockGoto).not.toHaveBeenCalled();
  });

  it('g followed by non-l resets sequence', () => {
    window.dispatchEvent(keyEvent('KeyG'));
    window.dispatchEvent(keyEvent('KeyX'));
    vi.advanceTimersByTime(100);
    window.dispatchEvent(keyEvent('KeyL'));
    expect(mockGoto).not.toHaveBeenCalled();
  });

  it('ignores shortcuts when input is focused', () => {
    const input = document.createElement('input');
    Object.defineProperty(document, 'activeElement', {
      value: input,
      writable: true,
      configurable: true,
    });
    window.dispatchEvent(keyEvent('Space'));
    expect(mockTogglePlay).not.toHaveBeenCalled();
  });

  it('ignores shortcuts when textarea is focused', () => {
    const textarea = document.createElement('textarea');
    Object.defineProperty(document, 'activeElement', {
      value: textarea,
      writable: true,
      configurable: true,
    });
    window.dispatchEvent(keyEvent('Space'));
    expect(mockTogglePlay).not.toHaveBeenCalled();
  });

  it('cleanup removes event listener', () => {
    cleanup?.();
    cleanup = undefined;
    window.dispatchEvent(keyEvent('Space'));
    expect(mockTogglePlay).not.toHaveBeenCalled();
  });
});
