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

import { isMac } from '$lib/components/CommandPalette/platform';
import {
  initKeyboardShortcuts,
  shouldIgnoreGlobalShortcut,
  shortcutBindings,
} from '../keyboardShortcuts';
import { commandPalette } from '$lib/stores/commandPalette.svelte';

function keyEvent(code: string, opts: Partial<KeyboardEventInit> = {}): KeyboardEvent {
  return new KeyboardEvent('keydown', { code, bubbles: true, cancelable: true, ...opts });
}

let cleanup: (() => void) | undefined;
const mounted: Element[] = [];

/** Append an element to the document (kept for teardown). */
function append(el: Element): Element {
  document.body.appendChild(el);
  mounted.push(el);
  return el;
}

/** Make an element the document's focused element, appending it if needed. */
function focus(el: Element): Element {
  if (!el.isConnected) append(el);
  Object.defineProperty(document, 'activeElement', {
    value: el,
    writable: true,
    configurable: true,
  });
  return el;
}

/** Focus the document itself (what a real `blur()` leaves behind). */
function blurToBody(): void {
  Object.defineProperty(document, 'activeElement', {
    value: document.body,
    writable: true,
    configurable: true,
  });
}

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
  for (const el of mounted.splice(0)) el.remove();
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

  it('g then q navigates to the queue (README claims it)', () => {
    window.dispatchEvent(keyEvent('KeyG'));
    window.dispatchEvent(keyEvent('KeyQ'));
    expect(mockGoto).toHaveBeenCalledWith('/queue');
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

describe('shouldIgnoreGlobalShortcut', () => {
  it('is false for body/document/null focus', () => {
    expect(shouldIgnoreGlobalShortcut(null)).toBe(false);
    blurToBody();
    expect(shouldIgnoreGlobalShortcut(document.body)).toBe(false);
    expect(shouldIgnoreGlobalShortcut(document.documentElement)).toBe(false);
  });

  it('is false for a plain non-interactive surface', () => {
    expect(shouldIgnoreGlobalShortcut(focus(document.createElement('div')))).toBe(false);
  });

  const nativeCases: Array<[string, () => Element]> = [
    ['an input', () => document.createElement('input')],
    ['a textarea', () => document.createElement('textarea')],
    ['a select', () => document.createElement('select')],
    ['a button', () => document.createElement('button')],
    [
      'an anchor',
      () => {
        const a = document.createElement('a');
        a.setAttribute('href', '#');
        return a;
      },
    ],
    ['an option', () => document.createElement('option')],
    [
      'a range input (volume control)',
      () => {
        const input = document.createElement('input');
        input.type = 'range';
        return input;
      },
    ],
    [
      'a contenteditable region',
      () => {
        const el = document.createElement('div');
        el.setAttribute('contenteditable', 'true');
        return el;
      },
    ],
    [
      'a role="button" row',
      () => {
        const el = document.createElement('div');
        el.setAttribute('role', 'button');
        el.tabIndex = 0;
        return el;
      },
    ],
    [
      'a role="slider" seek bar',
      () => {
        const el = document.createElement('div');
        el.setAttribute('role', 'slider');
        el.tabIndex = 0;
        return el;
      },
    ],
    [
      'a menu popup',
      () => {
        const el = document.createElement('div');
        el.setAttribute('role', 'menu');
        return el;
      },
    ],
    [
      'a menu item',
      () => {
        const el = document.createElement('div');
        el.setAttribute('role', 'menuitem');
        return el;
      },
    ],
  ];

  for (const [name, make] of nativeCases) {
    it(`is true for ${name}`, () => {
      expect(shouldIgnoreGlobalShortcut(focus(make()))).toBe(true);
    });
  }

  it('is true for a non-interactive child of a role="button" row', () => {
    const row = document.createElement('div');
    row.setAttribute('role', 'button');
    const child = document.createElement('span');
    row.appendChild(child);
    append(row);
    expect(shouldIgnoreGlobalShortcut(focus(child))).toBe(true);
  });

  it('is true for focus inside a contenteditable ancestor', () => {
    const editable = document.createElement('div');
    editable.setAttribute('contenteditable', '');
    const inner = document.createElement('p');
    editable.appendChild(inner);
    append(editable);
    expect(shouldIgnoreGlobalShortcut(focus(inner))).toBe(true);
  });

  it('is true while a role="dialog" is open, even with body focus', () => {
    const dialog = document.createElement('div');
    dialog.setAttribute('role', 'dialog');
    append(dialog);
    blurToBody();
    expect(shouldIgnoreGlobalShortcut(document.body)).toBe(true);
  });

  it('is true for an open <dialog> element', () => {
    append(document.createElement('dialog')).setAttribute('open', '');
    blurToBody();
    expect(shouldIgnoreGlobalShortcut(document.body)).toBe(true);
  });

  it('is false for a closed or hidden dialog', () => {
    append(document.createElement('dialog')); // closed: no [open]
    const hiddenDialog = document.createElement('div');
    hiddenDialog.setAttribute('role', 'dialog');
    hiddenDialog.setAttribute('hidden', '');
    append(hiddenDialog);
    blurToBody();
    expect(shouldIgnoreGlobalShortcut(document.body)).toBe(false);
  });

  it('is false for an aria-hidden dialog', () => {
    const dialog = document.createElement('div');
    dialog.setAttribute('role', 'dialog');
    dialog.setAttribute('aria-hidden', 'true');
    append(dialog);
    blurToBody();
    expect(shouldIgnoreGlobalShortcut(document.body)).toBe(false);
  });

  it('is true while a menu popup is open, even with body focus', () => {
    const menu = document.createElement('div');
    menu.setAttribute('role', 'menu');
    append(menu);
    blurToBody();
    expect(shouldIgnoreGlobalShortcut(document.body)).toBe(true);
  });

  it('is true inside a scrollable region', () => {
    const scroller = document.createElement('div');
    scroller.style.overflowY = 'auto';
    // jsdom has no layout engine: give the element real overflow metrics.
    Object.defineProperty(scroller, 'scrollHeight', { value: 500, configurable: true });
    Object.defineProperty(scroller, 'clientHeight', { value: 50, configurable: true });
    expect(shouldIgnoreGlobalShortcut(focus(scroller))).toBe(true);
  });

  it('is true for a descendant of a scrollable region', () => {
    const scroller = document.createElement('div');
    scroller.style.overflowY = 'auto';
    Object.defineProperty(scroller, 'scrollHeight', { value: 500, configurable: true });
    Object.defineProperty(scroller, 'clientHeight', { value: 50, configurable: true });
    const inner = document.createElement('span');
    scroller.appendChild(inner);
    append(scroller);
    expect(shouldIgnoreGlobalShortcut(focus(inner))).toBe(true);
  });

  it('is false when the region has overflow styles but is not overflowing', () => {
    const scroller = document.createElement('div');
    scroller.style.overflowY = 'auto';
    expect(shouldIgnoreGlobalShortcut(focus(scroller))).toBe(false);
  });
});

describe('Ctrl/Cmd+K command palette', () => {
  // `open()` no-ops without a mounted <CommandPalette /> host, so the tests
  // register one (mirroring a page mount) and remove it afterwards.
  let hostId: number;
  let unregister: (() => void) | undefined;

  beforeEach(() => {
    hostId = commandPalette.allocateHostId();
    unregister = commandPalette.registerHost(hostId);
    commandPalette.close();
  });

  afterEach(() => {
    unregister?.();
    commandPalette.close();
  });

  it('Ctrl+K opens the palette', () => {
    const ev = keyEvent('KeyK', { ctrlKey: true });
    window.dispatchEvent(ev);
    expect(commandPalette.isOpen).toBe(true);
    expect(ev.defaultPrevented).toBe(true);
  });

  it('Ctrl+K toggles: second press closes', () => {
    window.dispatchEvent(keyEvent('KeyK', { ctrlKey: true }));
    expect(commandPalette.isOpen).toBe(true);
    window.dispatchEvent(keyEvent('KeyK', { ctrlKey: true }));
    expect(commandPalette.isOpen).toBe(false);
  });

  it('Cmd+K (metaKey) also opens', () => {
    window.dispatchEvent(keyEvent('KeyK', { metaKey: true }));
    expect(commandPalette.isOpen).toBe(true);
  });

  it('works while a text input has focus (bypasses the ignore guard)', () => {
    focus(document.createElement('input'));
    window.dispatchEvent(keyEvent('KeyK', { ctrlKey: true }));
    expect(commandPalette.isOpen).toBe(true);
  });

  it('works while another dialog owns the keys', () => {
    const dialog = document.createElement('div');
    dialog.setAttribute('role', 'dialog');
    append(dialog);
    blurToBody();
    window.dispatchEvent(keyEvent('KeyK', { ctrlKey: true }));
    expect(commandPalette.isOpen).toBe(true);
  });

  it('plain K (no modifier) does not open the palette', () => {
    window.dispatchEvent(keyEvent('KeyK'));
    expect(commandPalette.isOpen).toBe(false);
  });

  it('no-ops when no <CommandPalette /> host is mounted', () => {
    unregister?.();
    unregister = undefined;
    const ev = keyEvent('KeyK', { ctrlKey: true });
    window.dispatchEvent(ev);
    expect(commandPalette.isOpen).toBe(false);
    // The hotkey is still consumed so the browser's own Ctrl+K (search bar)
    // never steals focus while the app is mounted on a page without a host.
    expect(ev.defaultPrevented).toBe(true);
  });
});

describe('handleKeydown scoping', () => {
  it('still handles Space on the body and prevents the default', () => {
    blurToBody();
    const ev = keyEvent('Space');
    window.dispatchEvent(ev);
    expect(mockTogglePlay).toHaveBeenCalledTimes(1);
    expect(ev.defaultPrevented).toBe(true);
  });

  it('ignores Space while a button has focus', () => {
    focus(document.createElement('button'));
    const ev = keyEvent('Space');
    window.dispatchEvent(ev);
    expect(ev.defaultPrevented).toBe(false);
    expect(mockTogglePlay).not.toHaveBeenCalled();
  });

  it('ignores Space while a link has focus', () => {
    const link = document.createElement('a');
    link.setAttribute('href', '/search');
    focus(link);
    const ev = keyEvent('Space');
    window.dispatchEvent(ev);
    expect(ev.defaultPrevented).toBe(false);
    expect(mockTogglePlay).not.toHaveBeenCalled();
  });

  it('ignores Space and arrows while a select has focus', () => {
    focus(document.createElement('select'));
    const space = keyEvent('Space');
    window.dispatchEvent(space);
    expect(space.defaultPrevented).toBe(false);
    expect(mockTogglePlay).not.toHaveBeenCalled();
    window.dispatchEvent(keyEvent('ArrowUp'));
    expect(mockSetVolume).not.toHaveBeenCalled();
  });

  it('ignores arrows while the seek slider has focus', () => {
    const seek = document.createElement('div');
    seek.setAttribute('role', 'slider');
    focus(seek);
    window.dispatchEvent(keyEvent('ArrowUp'));
    window.dispatchEvent(keyEvent('ArrowDown'));
    expect(mockSetVolume).not.toHaveBeenCalled();
  });

  it('ignores arrows while the volume control has focus', () => {
    const volume = document.createElement('input');
    volume.type = 'range';
    focus(volume);
    window.dispatchEvent(keyEvent('ArrowUp'));
    expect(mockSetVolume).not.toHaveBeenCalled();
  });

  it('ignores arrows while a scrollable list has focus', () => {
    const list = document.createElement('div');
    list.style.overflowY = 'auto';
    Object.defineProperty(list, 'scrollHeight', { value: 500, configurable: true });
    Object.defineProperty(list, 'clientHeight', { value: 50, configurable: true });
    focus(list);
    window.dispatchEvent(keyEvent('ArrowDown'));
    expect(mockSetVolume).not.toHaveBeenCalled();
  });

  it('ignores playback shortcuts while a dialog is open', () => {
    const dialog = document.createElement('div');
    dialog.setAttribute('role', 'dialog');
    append(dialog);
    blurToBody();
    const space = keyEvent('Space');
    window.dispatchEvent(space);
    expect(space.defaultPrevented).toBe(false);
    expect(mockTogglePlay).not.toHaveBeenCalled();
    window.dispatchEvent(keyEvent('ArrowDown'));
    expect(mockSetVolume).not.toHaveBeenCalled();
    // Escape has no global binding: it must pass through untouched so the
    // dialog's own listener decides what to do with it.
    const escape = keyEvent('Escape', { key: 'Escape' });
    window.dispatchEvent(escape);
    expect(escape.defaultPrevented).toBe(false);
  });

  it('ignores arrows while a menu popup is open', () => {
    const menu = document.createElement('div');
    menu.setAttribute('role', 'menu');
    append(menu);
    blurToBody();
    window.dispatchEvent(keyEvent('ArrowDown'));
    expect(mockSetVolume).not.toHaveBeenCalled();
  });

  it('still skips tracks with Shift+Arrow while a button has focus', () => {
    focus(document.createElement('button'));
    window.dispatchEvent(keyEvent('ArrowRight', { shiftKey: true }));
    expect(mockPlayNext).not.toHaveBeenCalled();
  });
});

describe('? shortcut help overlay (ticket 32)', () => {
  let unregister: (() => void) | undefined;

  beforeEach(() => {
    // openHelp() needs a mounted <CommandPalette /> host, like the palette.
    unregister = commandPalette.registerHost(commandPalette.allocateHostId());
    commandPalette.close();
    commandPalette.closeHelp();
  });

  afterEach(() => {
    unregister?.();
    commandPalette.close();
    commandPalette.closeHelp();
  });

  it('? opens the overlay', () => {
    const ev = keyEvent('Slash', { key: '?', shiftKey: true });
    window.dispatchEvent(ev);
    expect(commandPalette.isHelpOpen).toBe(true);
    expect(ev.defaultPrevented).toBe(true);
  });

  it('a second ? closes it (toggle)', () => {
    window.dispatchEvent(keyEvent('Slash', { key: '?' }));
    window.dispatchEvent(keyEvent('Slash', { key: '?' }));
    expect(commandPalette.isHelpOpen).toBe(false);
  });

  it('is ignored while typing — "?" in a field still types', () => {
    focus(document.createElement('input'));
    window.dispatchEvent(keyEvent('Slash', { key: '?' }));
    expect(commandPalette.isHelpOpen).toBe(false);
  });

  it('is ignored while another dialog owns the keys', () => {
    const dialog = document.createElement('div');
    dialog.setAttribute('role', 'dialog');
    append(dialog);
    blurToBody();
    window.dispatchEvent(keyEvent('Slash', { key: '?' }));
    expect(commandPalette.isHelpOpen).toBe(false);
  });

  it('no-ops without a mounted palette host', () => {
    unregister?.();
    unregister = undefined;
    window.dispatchEvent(keyEvent('Slash', { key: '?' }));
    expect(commandPalette.isHelpOpen).toBe(false);
  });

  it('the advertised bindings are unique and cover the handlers', () => {
    const bindings = shortcutBindings();
    expect(bindings.length).toBeGreaterThan(5);
    expect(new Set(bindings.map((b) => b.keys)).size).toBe(bindings.length);
    const keys = bindings.map((b) => b.keys);
    // Every handler-backed binding shows up: the media keys, both chords and
    // the palette hotkey — plus the overlay's own "?" row.
    expect(keys).toContain('Space');
    expect(keys).toContain('M');
    expect(keys).toContain('G L');
    expect(keys).toContain('G Q');
    expect(keys).toContain(isMac() ? '⌘K' : 'Ctrl+K');
    expect(keys).toContain('?');
  });
});
