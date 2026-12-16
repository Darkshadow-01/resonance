// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, waitFor, fireEvent } from '@testing-library/svelte';

const {
  mockGoto,
  mockTogglePlay,
  mockPlayNext,
  mockPlayPrevious,
  mockToggleShuffle,
  mockToggleRepeat,
  mockSetVolume,
  mockClearQueue,
  mockPlayTrack,
  mockPlayNextInQueue,
  mockRunSync,
  mockRunFullSync,
  mockShowToast,
  mockSearchLocal,
  mockSearchPlaylistsLocal,
  mockBrowseLibraryFacets,
  mockSearchRemote,
} = vi.hoisted(() => ({
  mockGoto: vi.fn(),
  mockTogglePlay: vi.fn(),
  mockPlayNext: vi.fn(),
  mockPlayPrevious: vi.fn(),
  mockToggleShuffle: vi.fn(),
  mockToggleRepeat: vi.fn(),
  mockSetVolume: vi.fn(),
  mockClearQueue: vi.fn(),
  mockPlayTrack: vi.fn(),
  mockPlayNextInQueue: vi.fn(),
  mockRunSync: vi.fn(),
  mockRunFullSync: vi.fn(),
  mockShowToast: vi.fn(),
  mockSearchLocal: vi.fn(),
  mockSearchPlaylistsLocal: vi.fn(),
  mockBrowseLibraryFacets: vi.fn(),
  mockSearchRemote: vi.fn(),
}));

vi.mock('$app/navigation', () => ({ goto: (...args: unknown[]) => mockGoto(...args) }));
vi.mock('$app/stores', async () => {
  const { readable } = await import('svelte/store');
  return { page: readable({ url: { pathname: '/' } }) };
});
vi.mock('$lib/stores/player.svelte', () => ({
  player: {
    get volume() {
      return 0.5;
    },
    togglePlay: mockTogglePlay,
    playNext: mockPlayNext,
    playPrevious: mockPlayPrevious,
    toggleShuffle: mockToggleShuffle,
    toggleRepeat: mockToggleRepeat,
    setVolume: mockSetVolume,
    clearQueue: mockClearQueue,
    playTrack: mockPlayTrack,
    playNextInQueue: mockPlayNextInQueue,
  },
}));
vi.mock('$lib/services/queries', () => ({
  searchLocal: (...args: unknown[]) => mockSearchLocal(...args),
  searchPlaylistsLocal: (...args: unknown[]) => mockSearchPlaylistsLocal(...args),
  browseLibraryFacets: (...args: unknown[]) => mockBrowseLibraryFacets(...args),
  searchRemote: (...args: unknown[]) => mockSearchRemote(...args),
}));
vi.mock('$lib/services/sync', () => ({
  runSync: mockRunSync,
  runFullSync: mockRunFullSync,
}));
vi.mock('$lib/stores/sync-progress.svelte', () => ({
  syncProgress: { isSyncing: false },
}));
vi.mock('$lib/stores/toast.svelte', () => ({
  toast: { showToast: mockShowToast },
}));

import CommandPalette from '../CommandPalette.svelte';
import { COMMANDS } from '../commands';
import { commandPalette } from '$lib/stores/commandPalette.svelte';
import { paletteShortcutLabel } from '../platform';
import { initKeyboardShortcuts } from '$lib/services/keyboardShortcuts';

const input = () => screen.getByRole('combobox', { name: 'Type a command' }) as HTMLInputElement;
const dialog = () => screen.queryByRole('dialog', { name: 'Command palette' });

function keyDown(target: Element | Document | Window, init: KeyboardEventInit) {
  return fireEvent.keyDown(target, init);
}

let endShortcuts: (() => void) | undefined;
let trigger: HTMLButtonElement | undefined;

beforeEach(() => {
  vi.clearAllMocks();
  localStorage.clear();
  mockSearchLocal.mockResolvedValue({ artists: [], albums: [], tracks: [] });
  mockSearchPlaylistsLocal.mockResolvedValue([]);
  mockBrowseLibraryFacets.mockResolvedValue({ artists: [], albums: [], tracks: [] });
  mockSearchRemote.mockResolvedValue({ artists: [], albums: [], tracks: [] });
  commandPalette.close();
  endShortcuts = initKeyboardShortcuts();
  // Focus restore needs a real trigger element outside the component.
  trigger = document.createElement('button');
  trigger.textContent = 'Open palette';
  document.body.appendChild(trigger);
  trigger.focus();
});

afterEach(() => {
  endShortcuts?.();
  endShortcuts = undefined;
  commandPalette.close();
  commandPalette.closeHelp();
  trigger?.remove();
  trigger = undefined;
  cleanup();
});

/** Open the palette with the Ctrl+K hotkey and wait for the input focus. */
async function openWithHotkey(): Promise<void> {
  keyDown(window, { code: 'KeyK', ctrlKey: true });
  await waitFor(() => expect(dialog()).not.toBeNull());
  await waitFor(() => expect(input()).toHaveFocus());
}

describe('CommandPalette opening and closing', () => {
  it('Ctrl+K opens the dialog and focuses the input', async () => {
    render(CommandPalette);
    await openWithHotkey();
    expect(commandPalette.isOpen).toBe(true);
  });

  it('Escape closes and restores focus to the trigger', async () => {
    render(CommandPalette);
    await openWithHotkey();
    const triggerEl = trigger!;
    keyDown(document, { key: 'Escape' });
    await waitFor(() => expect(dialog()).toBeNull());
    expect(commandPalette.isOpen).toBe(false);
    expect(triggerEl).toHaveFocus();
  });

  it('a second Ctrl+K closes the palette', async () => {
    render(CommandPalette);
    await openWithHotkey();
    keyDown(window, { code: 'KeyK', ctrlKey: true });
    await waitFor(() => expect(dialog()).toBeNull());
  });

  it('clicking the backdrop closes the palette', async () => {
    render(CommandPalette);
    await openWithHotkey();
    await fireEvent.click(screen.getByRole('button', { name: 'Close command palette' }));
    await waitFor(() => expect(dialog()).toBeNull());
  });

  it('only one host renders the dialog even when two pages are mounted', async () => {
    render(CommandPalette);
    render(CommandPalette);
    await openWithHotkey();
    expect(document.querySelectorAll('[role="dialog"][aria-label="Command palette"]')).toHaveLength(
      1,
    );
  });
});

describe('CommandPalette ARIA contract', () => {
  it('exposes dialog/combobox/listbox/option roles and activedescendant', async () => {
    render(CommandPalette);
    await openWithHotkey();

    const panel = screen.getByRole('dialog', { name: 'Command palette' });
    expect(panel).toHaveAttribute('aria-modal', 'true');

    const combo = input();
    expect(combo).toHaveAttribute('aria-controls', 'cp-listbox');
    expect(combo).toHaveAttribute('aria-autocomplete', 'list');
    expect(combo.getAttribute('aria-activedescendant')).toBe('cp-opt-go-home');

    const listbox = screen.getByRole('listbox', { name: 'Commands' });
    expect(listbox.id).toBe('cp-listbox');

    const options = screen.getAllByRole('option');
    expect(options).toHaveLength(COMMANDS.length);
    // Exactly one option is aria-selected (the active one).
    expect(options.filter((o) => o.getAttribute('aria-selected') === 'true')).toHaveLength(1);
    expect(options[0]).toHaveAttribute('aria-selected', 'true');
  });

  it('renders a shortcut hint for commands that have one', async () => {
    render(CommandPalette);
    await openWithHotkey();
    const playPause = screen.getByRole('option', { name: /Play \/ Pause/ });
    expect(playPause.textContent).toContain('Space');
    // Footer shows the platform hotkey label.
    expect(screen.getByText(paletteShortcutLabel())).toBeInTheDocument();
  });
});

describe('CommandPalette fuzzy filtering', () => {
  it('typing a query narrows the option list', async () => {
    render(CommandPalette);
    await openWithHotkey();
    fireEvent.input(input(), { target: { value: 'playlists' } });
    await waitFor(() => expect(screen.getAllByRole('option')).toHaveLength(1));
    expect(screen.getByRole('option', { name: /Playlists/ })).toBeInTheDocument();
    expect(screen.queryByRole('option', { name: /Go Home/ })).toBeNull();
  });

  it('shows an empty state when nothing matches', async () => {
    render(CommandPalette);
    await openWithHotkey();
    fireEvent.input(input(), { target: { value: 'zzzzzz' } });
    await waitFor(() => expect(screen.getByText(/No commands match/)).toBeInTheDocument());
    expect(screen.queryByRole('listbox')).toBeNull();
  });

  it('finds nothing for surfaces that do not exist (podcast, radio)', async () => {
    render(CommandPalette);
    await openWithHotkey();
    for (const missing of ['podcast', 'radio']) {
      fireEvent.input(input(), { target: { value: missing } });
      await waitFor(() => expect(screen.getByText(/No commands match/)).toBeInTheDocument());
      expect(screen.queryByRole('listbox')).toBeNull();
    }
  });
});

describe('CommandPalette keyboard navigation', () => {
  it('ArrowDown/ArrowUp move the active option with wrap-around', async () => {
    render(CommandPalette);
    await openWithHotkey();
    const combo = input();
    expect(combo.getAttribute('aria-activedescendant')).toBe('cp-opt-go-home');

    // Up from the first option wraps to the last (full-resync).
    await keyDown(document, { key: 'ArrowUp' });
    expect(combo.getAttribute('aria-activedescendant')).toBe('cp-opt-full-resync');

    // Down from the last wraps back to the first.
    await keyDown(document, { key: 'ArrowDown' });
    expect(combo.getAttribute('aria-activedescendant')).toBe('cp-opt-go-home');
  });

  it('Home/End jump to the first/last option', async () => {
    render(CommandPalette);
    await openWithHotkey();
    const combo = input();
    await keyDown(document, { key: 'End' });
    expect(combo.getAttribute('aria-activedescendant')).toBe('cp-opt-full-resync');
    await keyDown(document, { key: 'Home' });
    expect(combo.getAttribute('aria-activedescendant')).toBe('cp-opt-go-home');
  });

  it('Enter runs the active command and closes the palette', async () => {
    render(CommandPalette);
    await openWithHotkey();
    await keyDown(document, { key: 'Enter' }); // active = Go Home
    await waitFor(() => expect(mockGoto).toHaveBeenCalledWith('/'));
    await waitFor(() => expect(dialog()).toBeNull());
  });

  it('type-then-Enter runs the filtered command', async () => {
    render(CommandPalette);
    await openWithHotkey();
    fireEvent.input(input(), { target: { value: 'settings' } });
    await waitFor(() => expect(screen.getAllByRole('option')).toHaveLength(1));
    await keyDown(document, { key: 'Enter' });
    await waitFor(() => expect(mockGoto).toHaveBeenCalledWith('/settings'));
  });

  it('Tab cycles focus inside the panel', async () => {
    render(CommandPalette);
    await openWithHotkey();
    await keyDown(document, { key: 'Tab' });
    expect(document.activeElement?.id).toBe('cp-opt-go-home');
  });

  it('clicking an option runs it', async () => {
    render(CommandPalette);
    await openWithHotkey();
    await fireEvent.click(screen.getByRole('option', { name: /^Settings/ }));
    await waitFor(() => expect(mockGoto).toHaveBeenCalledWith('/settings'));
    await waitFor(() => expect(dialog()).toBeNull());
  });

  it('shows an error toast when a command fails', async () => {
    render(CommandPalette);
    await openWithHotkey();
    fireEvent.input(input(), { target: { value: 'play / pause' } });
    await waitFor(() => expect(screen.getAllByRole('option')).toHaveLength(1));
    mockTogglePlay.mockImplementationOnce(() => {
      throw new Error('boom');
    });
    await keyDown(document, { key: 'Enter' });
    await waitFor(() =>
      expect(mockShowToast).toHaveBeenCalledWith(
        expect.objectContaining({ type: 'error', title: 'Command failed' }),
      ),
    );
    // The palette still closed before the command ran.
    expect(dialog()).toBeNull();
  });
});

describe('CommandPalette "Show queue"', () => {
  it('navigates to the queue route and closes the palette', async () => {
    render(CommandPalette);
    await openWithHotkey();
    fireEvent.input(input(), { target: { value: 'queue' } });
    await waitFor(() => expect(screen.getAllByRole('option')).toHaveLength(2));
    // "Show queue" ranks above "Clear queue" (shorter target).
    await keyDown(document, { key: 'Enter' });
    await waitFor(() => expect(mockGoto).toHaveBeenCalledWith('/queue'));
    // execute() closes the palette before the command runs.
    await waitFor(() => expect(dialog()).toBeNull());
    expect(commandPalette.isOpen).toBe(false);
  });
});

describe('? overlay mounted inside CommandPalette (ticket 32)', () => {
  const helpDialog = () => document.querySelector('[role="dialog"][aria-labelledby="sh-title"]');

  /** `?` sits behind the ignore guard, so focus must not be on a control. */
  function blurToBody() {
    trigger?.blur();
  }

  it('? opens the shortcut overlay through the mounted host', async () => {
    render(CommandPalette);
    blurToBody();
    keyDown(window, { key: '?', code: 'Slash', shiftKey: true });
    await waitFor(() => expect(helpDialog()).not.toBeNull());
    // One modal at a time: the palette itself stays closed.
    expect(dialog()).toBeNull();
    expect(commandPalette.isHelpOpen).toBe(true);
  });

  it('exactly one overlay renders even with two mounted hosts', async () => {
    render(CommandPalette);
    render(CommandPalette);
    blurToBody();
    keyDown(window, { key: '?', code: 'Slash', shiftKey: true });
    await waitFor(() => expect(helpDialog()).not.toBeNull());
    expect(document.querySelectorAll('[role="dialog"][aria-labelledby="sh-title"]')).toHaveLength(
      1,
    );
  });

  it('Escape closes the overlay and the palette hotkey still works after', async () => {
    render(CommandPalette);
    blurToBody();
    keyDown(window, { key: '?', code: 'Slash', shiftKey: true });
    await waitFor(() => expect(helpDialog()).not.toBeNull());

    keyDown(helpDialog()!, { key: 'Escape' });
    await waitFor(() => expect(helpDialog()).toBeNull());

    await openWithHotkey();
    expect(dialog()).not.toBeNull();
  });
});

describe('Unified Spotlight music search', () => {
  it('plays a matching track on Enter and queues next on Shift+Enter', async () => {
    const track = {
      id: 'tr-amber',
      title: 'Amber Room',
      album: 'Warm Tubes',
      artist: 'The Valves',
      track: 1,
      year: 2024,
      genre: 'Jazz',
      cover_art: null,
      size: 28_000_000,
      duration: 215,
      bit_rate: 1411,
      path: '/music/amber-room.flac',
      album_id: 'alb-1',
      artist_id: 'art-1',
      starred: null,
      bit_depth: 24,
      sampling_rate: 96_000,
      channel_count: 2,
      suffix: 'flac',
    };
    mockSearchLocal.mockResolvedValue({ artists: [], albums: [], tracks: [track] });

    render(CommandPalette);
    await openWithHotkey();
    fireEvent.input(input(), { target: { value: 'amber room' } });

    const option = await screen.findByRole('option', { name: /Amber Room/ });
    expect(option.textContent).toContain('FLAC 24/96');

    await keyDown(document, { key: 'Enter', shiftKey: true });
    await waitFor(() => expect(mockPlayNextInQueue).toHaveBeenCalledWith(track));
    expect(dialog()).not.toBeNull();

    await keyDown(document, { key: 'Enter' });
    await waitFor(() => expect(mockPlayTrack).toHaveBeenCalledWith(track, [track]));
    await waitFor(() => expect(dialog()).toBeNull());
  });

  it('navigates to albums, artists, and playlists filtered via Spotlight scopes', async () => {
    mockSearchLocal.mockResolvedValue({
      artists: [],
      albums: [
        {
          id: 'alb-42',
          name: 'Night Session',
          artist: 'Miles',
          artist_id: 'art-42',
          song_count: 8,
          duration: 1800,
          created: null,
          cover_art: null,
          year: 1965,
          genre: 'Jazz',
          starred: null,
        },
      ],
      tracks: [],
    });

    render(CommandPalette);
    await openWithHotkey();
    await fireEvent.click(screen.getByRole('button', { name: 'Albums' }));
    fireEvent.input(input(), { target: { value: 'night' } });

    await screen.findByRole('option', { name: /Night Session/ });
    await keyDown(document, { key: 'Enter' });
    await waitFor(() => expect(mockGoto).toHaveBeenCalledWith('/album/alb-42'));
  });

  it('renders recent Spotlight queries on reopen so users can rerun them in one click', async () => {
    localStorage.setItem('resonance.spotlight_recent', JSON.stringify(['blue train']));
    render(CommandPalette);
    await openWithHotkey();

    const chip = screen.getByRole('button', { name: 'blue train' });
    await fireEvent.click(chip);
    expect(input().value).toBe('blue train');
  });

  it('renders non-contiguous fuzzy command category groups alongside music matches without duplicate-key errors', async () => {
    mockSearchLocal.mockResolvedValue({
      artists: [],
      albums: [
        {
          id: 'al-glass',
          name: 'Glass Hours',
          artist: 'Aurora Vale',
          artist_id: 'ar-aurora',
          song_count: 10,
          duration: 2400,
          created: null,
          cover_art: null,
          year: 2024,
          genre: 'Ambient',
          starred: null,
        },
      ],
      tracks: [],
    });

    render(CommandPalette);
    await openWithHotkey();
    // Single-letter fuzzy query interleaves Navigation and Playback command groups.
    fireEvent.input(input(), { target: { value: 'l' } });

    await screen.findByRole('option', { name: /Glass Hours/ });
    expect(screen.getAllByRole('option').length).toBeGreaterThan(2);
  });
});
