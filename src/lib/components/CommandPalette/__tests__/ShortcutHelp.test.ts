// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, waitFor, fireEvent } from '@testing-library/svelte';

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('$lib/stores/player.svelte', () => ({
  player: {
    get volume() {
      return 0.5;
    },
    togglePlay: vi.fn(),
    playNext: vi.fn(),
    playPrevious: vi.fn(),
    setVolume: vi.fn(),
  },
}));

import ShortcutHelp from '../ShortcutHelp.svelte';
import { commandPalette } from '$lib/stores/commandPalette.svelte';
import { shortcutBindings, initKeyboardShortcuts } from '$lib/services/keyboardShortcuts';

const dialog = () => screen.queryByRole('dialog', { name: 'Keyboard shortcuts' });
const closeButton = () => screen.getByRole('button', { name: 'Close' });

function keyDown(target: Element | Document | Window, init: KeyboardEventInit) {
  return fireEvent.keyDown(target, init);
}

let endShortcuts: (() => void) | undefined;
let unregister: (() => void) | undefined;
let trigger: HTMLDivElement | undefined;

beforeEach(() => {
  commandPalette.close();
  commandPalette.closeHelp();
  // The overlay shares the palette host registry: without a host, openHelp
  // is a no-op (same contract as Ctrl+K with no <CommandPalette /> mounted).
  unregister = commandPalette.registerHost(commandPalette.allocateHostId());
  endShortcuts = initKeyboardShortcuts();
  // A focusable *non-interactive* div: `?` sits behind the ignore guard (a
  // button would swallow it, like a text field would), and this element is
  // what focus must return to on close.
  trigger = document.createElement('div');
  trigger.tabIndex = 0;
  document.body.appendChild(trigger);
  trigger.focus();
});

afterEach(() => {
  endShortcuts?.();
  endShortcuts = undefined;
  unregister?.();
  unregister = undefined;
  commandPalette.close();
  commandPalette.closeHelp();
  trigger?.remove();
  trigger = undefined;
  cleanup();
});

/** Open via the real `?` binding and wait for the dialog. */
async function openWithQuestionMark(): Promise<void> {
  keyDown(window, { key: '?', code: 'Slash', shiftKey: true });
  await waitFor(() => expect(dialog()).not.toBeNull());
}

describe('ShortcutHelp overlay (ticket 32)', () => {
  it('renders nothing until ? is pressed', () => {
    render(ShortcutHelp, { primary: true });
    expect(dialog()).toBeNull();
  });

  it('? opens the overlay', async () => {
    render(ShortcutHelp, { primary: true });
    await openWithQuestionMark();
    expect(dialog()).toHaveAttribute('aria-modal', 'true');
  });

  it('lists every advertised binding with its description', async () => {
    render(ShortcutHelp, { primary: true });
    await openWithQuestionMark();

    const rows = document.querySelectorAll('.sh-row');
    expect(rows).toHaveLength(shortcutBindings().length);

    // Spot-check the bindings the README and the key tables promise.
    expect(screen.getByText('Space')).toBeInTheDocument();
    expect(screen.getByText('Play/Pause')).toBeInTheDocument();
    expect(screen.getByText('G L')).toBeInTheDocument();
    expect(screen.getByText('G Q')).toBeInTheDocument();
    expect(screen.getByText('Go to Queue')).toBeInTheDocument();
    expect(screen.getByText('?')).toBeInTheDocument();
    expect(screen.getByText('Show keyboard shortcuts')).toBeInTheDocument();
  });

  it('Escape closes it and returns focus to the opener', async () => {
    render(ShortcutHelp, { primary: true });
    await openWithQuestionMark();

    keyDown(dialog()!, { key: 'Escape' });

    await waitFor(() => expect(dialog()).toBeNull());
    expect(trigger).toHaveFocus();
  });

  it('a second ? closes it', async () => {
    render(ShortcutHelp, { primary: true });
    await openWithQuestionMark();

    keyDown(dialog()!, { key: '?', code: 'Slash', shiftKey: true });

    await waitFor(() => expect(dialog()).toBeNull());
  });

  it('the backdrop and the close button both dismiss it', async () => {
    render(ShortcutHelp, { primary: true });
    await openWithQuestionMark();

    await fireEvent.click(screen.getByRole('button', { name: 'Close keyboard shortcuts' }));
    await waitFor(() => expect(dialog()).toBeNull());

    await openWithQuestionMark();
    await fireEvent.click(closeButton());
    await waitFor(() => expect(dialog()).toBeNull());
  });

  it('Tab cycles focus inside the panel instead of escaping it', async () => {
    render(ShortcutHelp, { primary: true });
    await openWithQuestionMark();

    // The close button is the only focusable in the panel — a Tab that leaked
    // would move focus to the trigger/body behind the overlay.
    await waitFor(() => expect(closeButton()).toHaveFocus());
    keyDown(dialog()!, { key: 'Tab' });
    expect(closeButton()).toHaveFocus();
  });

  it('one modal at a time: opening the palette closes the overlay', async () => {
    render(ShortcutHelp, { primary: true });
    await openWithQuestionMark();

    commandPalette.open();

    expect(commandPalette.isOpen).toBe(true);
    await waitFor(() => expect(dialog()).toBeNull());
  });

  it('one modal at a time: opening the overlay closes the palette', () => {
    render(ShortcutHelp, { primary: true });
    commandPalette.open();
    expect(commandPalette.isOpen).toBe(true);

    commandPalette.openHelp();

    expect(commandPalette.isHelpOpen).toBe(true);
    expect(commandPalette.isOpen).toBe(false);
  });

  it('a secondary host renders nothing while another owns the overlay', async () => {
    render(ShortcutHelp, { primary: false });
    keyDown(window, { key: '?', code: 'Slash' });
    // The store opens (a host is registered), but this non-primary host must
    // not draw a second dialog.
    expect(commandPalette.isHelpOpen).toBe(true);
    expect(dialog()).toBeNull();
  });
});
