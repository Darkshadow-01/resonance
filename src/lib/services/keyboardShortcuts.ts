import { player } from '$lib/stores/player.svelte';
import { commandPalette } from '$lib/stores/commandPalette.svelte';
import { companion } from '$lib/stores/companion.svelte';
import { goto } from '$app/navigation';
import { isMac } from '$lib/components/CommandPalette/platform';

interface Shortcut {
  key: string;
  ctrl?: boolean;
  shift?: boolean;
  alt?: boolean;
  description: string;
  action: () => void;
}

const shortcuts: Shortcut[] = [
  { key: 'Space', description: 'Play/Pause', action: () => player.togglePlay() },
  {
    key: 'ArrowRight',
    shift: true,
    description: 'Next track',
    action: () => player.playNext(),
  },
  {
    key: 'ArrowLeft',
    shift: true,
    description: 'Previous track',
    action: () => player.playPrevious(),
  },
  {
    key: 'ArrowUp',
    description: 'Volume up',
    action: () => player.setVolume(Math.min(player.volume + 0.05, 1)),
  },
  {
    key: 'ArrowDown',
    description: 'Volume down',
    action: () => player.setVolume(Math.max(player.volume - 0.05, 0)),
  },
  {
    key: 'KeyM',
    description: 'Mute/Unmute',
    action: () => player.setVolume(player.volume > 0 ? 0 : 1),
  },
  // Modifier hotkeys bypass `shouldIgnoreGlobalShortcut`: Ctrl/Cmd+K must
  // open the palette even while typing in a field or while another dialog
  // owns the keys (the store no-ops when no <CommandPalette /> is mounted).
  {
    key: 'KeyK',
    ctrl: true,
    description: 'Toggle command palette',
    action: () => commandPalette.toggle(),
  },
  {
    key: 'Backslash',
    ctrl: true,
    description: 'Toggle companion panel',
    action: () => companion.toggle(),
  },
  {
    key: 'KeyF',
    description: 'Toggle stillness mode',
    action: () => {
      if (typeof window !== 'undefined' && window.location.pathname === '/now-playing') {
        window.history.back();
      } else {
        void goto('/now-playing');
      }
    },
  },
];

/**
 * Two-key sequences ("G …"). One table drives both the handler and the `?`
 * overlay, so a chord cannot be documented without existing (ticket 32).
 */
const CHORDS: Array<{
  /** Second key of the sequence (`event.code`). */
  then: string;
  /** Display label for the overlay. */
  keys: string;
  description: string;
  run: () => void;
}> = [
  { then: 'KeyL', keys: 'G L', description: 'Go to Library', run: () => goto('/') },
  { then: 'KeyQ', keys: 'G Q', description: 'Go to Queue', run: () => goto('/queue') },
];

/** Symbolic names for the keys whose `event.code` is not the printed legend. */
const KEY_LABELS: Record<string, string> = {
  Space: 'Space',
  ArrowRight: '→',
  ArrowLeft: '←',
  ArrowUp: '↑',
  ArrowDown: '↓',
  Backslash: '\\',
};

function keyLabel(s: Shortcut): string {
  const parts: string[] = [];
  if (s.ctrl) parts.push(isMac() ? '⌘' : 'Ctrl');
  if (s.shift) parts.push('Shift');
  if (s.alt) parts.push('Alt');
  parts.push(KEY_LABELS[s.key] ?? s.key.replace(/^Key/, ''));
  if (parts[0] === '⌘' && parts.length === 2) return `⌘${parts[1]}`;
  return parts.join('+');
}

/**
 * Every binding the `?` overlay lists — derived from the tables the keydown
 * handler itself reads, so the panel cannot advertise a shortcut that does
 * nothing (ticket 32).
 */
export function shortcutBindings(): Array<{ keys: string; description: string }> {
  return [
    ...shortcuts.map((s) => ({ keys: keyLabel(s), description: s.description })),
    ...CHORDS.map((c) => ({ keys: c.keys, description: c.description })),
    { keys: ':', description: 'Open command bar' },
    { keys: '?', description: 'Show keyboard shortcuts' },
  ];
}

let pendingG = false;
let gTimeout: ReturnType<typeof setTimeout> | null = null;

/**
 * Focused elements whose own keyboard contract must win over the global
 * shortcuts: text entry (input/textarea/select/contenteditable), native
 * activation (button/anchor/option) and their ARIA equivalents (a TrackRow is
 * `role="button"`, the seek bar is `role="slider"`, the playlist popup is a
 * menu). Matched with `closest()` so focus *inside* one of these — e.g. a
 * button nested in a row — counts as being in it.
 */
const NATIVE_KEYS_SELECTOR = [
  'input',
  'textarea',
  'select',
  'option',
  'button',
  'a',
  '[contenteditable]:not([contenteditable="false"])',
  '[role="button"]',
  '[role="slider"]',
  '[role="menu"]',
  '[role^="menuitem"]', // menuitem / menuitemcheckbox / menuitemradio
  '[role="listbox"]',
  '[role="option"]',
  '[role="combobox"]',
  '[role="grid"]',
  '[role="gridcell"]',
  '[role="tab"]',
  '[role="switch"]',
  '[role="checkbox"]',
  '[role="radio"]',
  '[role="spinbutton"]',
  '[role="textbox"]',
  '[role="searchbox"]',
  '[role="link"]',
].join(',');

/**
 * True while a dialog or menu surface is on screen. Every such surface in
 * the app is conditionally rendered, so presence means open; the guards skip
 * one that is hidden by attribute, inline style, or (in a real browser) CSS.
 */
function isModalSurfaceOpen(): boolean {
  const surfaces = document.querySelectorAll(
    'dialog[open], [role="dialog"], [role="alertdialog"], [role="menu"]',
  );
  for (const surface of surfaces) {
    if (surface.hasAttribute('hidden') || surface.getAttribute('aria-hidden') === 'true') {
      continue;
    }
    const inline = (surface as HTMLElement).style;
    if (inline.display === 'none' || inline.visibility === 'hidden') continue;
    // checkVisibility also catches stylesheet-hidden surfaces (e.g. a
    // `hidden` class); jsdom has no layout engine and lacks the method.
    const check = (surface as HTMLElement).checkVisibility;
    if (typeof check === 'function' && !check.call(surface, { visibilityProperty: true })) {
      continue;
    }
    return true;
  }
  return false;
}

/** Whether arrow/space keys would scroll `el` natively (overflow AND overflowed). */
function isScrollable(el: Element): boolean {
  const style = getComputedStyle(el);
  const scrollableY =
    (style.overflowY === 'auto' || style.overflowY === 'scroll') &&
    el.scrollHeight > el.clientHeight + 1;
  const scrollableX =
    (style.overflowX === 'auto' || style.overflowX === 'scroll') &&
    el.scrollWidth > el.clientWidth + 1;
  return scrollableY || scrollableX;
}

/**
 * Whether the global shortcuts must yield to the focused element or to an
 * open dialog/menu. Exported for direct testing; the keydown handler calls
 * it with the current `document.activeElement`.
 */
export function shouldIgnoreGlobalShortcut(
  active: Element | null = document.activeElement,
): boolean {
  // An open dialog/menu owns the keys until it closes: Space, arrows and
  // Escape all have meaning inside the surface (FullPlayer binds Escape).
  if (isModalSurfaceOpen()) return true;

  // No focus, or focus on the document itself: the playback/media shortcuts
  // are deliberately app-global in this state — this is the contract the
  // body-focus probe in tests/e2e/home-player.spec.ts pins.
  if (!active || active === document.body || active === document.documentElement) return false;

  if (active.closest(NATIVE_KEYS_SELECTOR) !== null) return true;

  // Arrow keys scroll a focused scroll region natively; do not consume them.
  for (let node: Element | null = active; node !== null; node = node.parentElement) {
    if (isScrollable(node)) return true;
  }
  return false;
}

function findShortcut(event: KeyboardEvent): Shortcut | undefined {
  return shortcuts.find((s) => {
    const keyMatch = s.key === event.code;
    const ctrlMatch = s.ctrl ? event.ctrlKey || event.metaKey : !(event.ctrlKey || event.metaKey);
    const shiftMatch = s.shift ? event.shiftKey : !event.shiftKey;
    const altMatch = s.alt ? event.altKey : !event.altKey;
    return keyMatch && ctrlMatch && shiftMatch && altMatch;
  });
}

function handleKeydown(event: KeyboardEvent) {
  // Modifier hotkeys are app-global: matched *before* the ignore guard so
  // Ctrl/Cmd+K opens the palette from inside a text field, a select, or on
  // top of another dialog. Non-modifier shortcuts fall through to the guard.
  const shortcut = findShortcut(event);
  if (shortcut?.ctrl) {
    event.preventDefault();
    shortcut.action();
    return;
  }

  if (shouldIgnoreGlobalShortcut()) return;

  // Chilpa-inspired ":" quick command line trigger
  if (event.key === ':') {
    event.preventDefault();
    commandPalette.open();
    return;
  }

  // "?" — the shortcut-help overlay. Matched on `event.key` so it follows the
  // layout the user actually types on, and deliberately *behind* the ignore
  // guard so a "?" typed into a field still inserts the character.
  if (event.key === '?') {
    event.preventDefault();
    commandPalette.toggleHelp();
    return;
  }

  // Two-key sequences: a matching second key runs the chord (G L, G Q); any
  // other key just clears the pending state and keeps being processed.
  if (pendingG) {
    const chord = CHORDS.find((c) => c.then === event.code);
    pendingG = false;
    if (gTimeout) clearTimeout(gTimeout);
    if (chord) {
      event.preventDefault();
      chord.run();
      return;
    }
  }

  if (event.code === 'KeyG' && !event.ctrlKey && !event.altKey && !event.shiftKey) {
    pendingG = true;
    gTimeout = setTimeout(() => {
      pendingG = false;
    }, 1000);
    return;
  }

  if (shortcut) {
    event.preventDefault();
    shortcut.action();
  }
}

export function initKeyboardShortcuts() {
  window.addEventListener('keydown', handleKeydown);
  return () => window.removeEventListener('keydown', handleKeydown);
}
