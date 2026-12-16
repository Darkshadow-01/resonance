// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { readable } from 'svelte/store';

const {
  mockGoto,
  mockTogglePlay,
  mockPlayNext,
  mockPlayPrevious,
  mockToggleShuffle,
  mockToggleRepeat,
  mockSetVolume,
  mockClearQueue,
  mockRunSync,
  mockRunFullSync,
} = vi.hoisted(() => ({
  mockGoto: vi.fn(),
  mockTogglePlay: vi.fn(),
  mockPlayNext: vi.fn(),
  mockPlayPrevious: vi.fn(),
  mockToggleShuffle: vi.fn(),
  mockToggleRepeat: vi.fn(),
  mockSetVolume: vi.fn(),
  mockClearQueue: vi.fn(),
  mockRunSync: vi.fn(),
  mockRunFullSync: vi.fn(),
}));

vi.mock('$app/navigation', () => ({ goto: (...args: unknown[]) => mockGoto(...args) }));
vi.mock('$app/stores', () => ({
  page: readable({ url: { pathname: '/' } }),
}));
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
  },
}));
vi.mock('$lib/services/sync', () => ({
  runSync: mockRunSync,
  runFullSync: mockRunFullSync,
}));
vi.mock('$lib/stores/sync-progress.svelte', () => ({
  syncProgress: { isSyncing: false },
}));

import { COMMANDS } from '../commands';
import { rankCommands } from '../fuzzy';

function byId(id: string) {
  const cmd = COMMANDS.find((c) => c.id === id);
  if (!cmd) throw new Error(`command not registered: ${id}`);
  return cmd;
}

beforeEach(() => {
  vi.clearAllMocks();
});

describe('command registry shape', () => {
  it('ids are unique', () => {
    const ids = COMMANDS.map((c) => c.id);
    expect(new Set(ids).size).toBe(ids.length);
  });

  it('every command belongs to a known category and carries a title + icon', () => {
    for (const c of COMMANDS) {
      expect(['Navigation', 'Playback', 'Queue', 'Sync']).toContain(c.category);
      expect(c.title.length).toBeGreaterThan(0);
      expect(c.icon).toBeTruthy();
      expect(typeof c.run).toBe('function');
    }
  });
});

describe('navigation commands', () => {
  const routes: Array<[string, string]> = [
    ['go-home', '/'],
    ['go-browse', '/genres'],
    ['go-folders', '/folders'],
    ['go-playlists', '/playlists'],
    ['go-downloads', '/downloads'],
    ['go-settings', '/settings'],
    ['go-diagnostics', '/diagnostics'],
  ];

  for (const [id, path] of routes) {
    it(`${id} navigates to ${path}`, async () => {
      await byId(id).run();
      expect(mockGoto).toHaveBeenCalledWith(path);
    });
  }

  it('focus-search navigates to /search and focuses the search field', async () => {
    const input = document.createElement('input');
    input.setAttribute('aria-label', 'Search library');
    document.body.appendChild(input);
    try {
      await byId('focus-search').run();
      expect(mockGoto).toHaveBeenCalledWith('/search');
      expect(document.activeElement).toBe(input);
    } finally {
      input.remove();
    }
  });
});

describe('playback commands', () => {
  it('toggle-play calls player.togglePlay', () => {
    byId('toggle-play').run();
    expect(mockTogglePlay).toHaveBeenCalledTimes(1);
  });

  it('next-track calls player.playNext', () => {
    byId('next-track').run();
    expect(mockPlayNext).toHaveBeenCalledTimes(1);
  });

  it('previous-track calls player.playPrevious', () => {
    byId('previous-track').run();
    expect(mockPlayPrevious).toHaveBeenCalledTimes(1);
  });

  it('toggle-shuffle calls player.toggleShuffle', () => {
    byId('toggle-shuffle').run();
    expect(mockToggleShuffle).toHaveBeenCalledTimes(1);
  });

  it('toggle-repeat calls player.toggleRepeat', () => {
    byId('toggle-repeat').run();
    expect(mockToggleRepeat).toHaveBeenCalledTimes(1);
  });

  it('toggle-mute mutes when volume > 0 (mirrors global KeyM)', () => {
    byId('toggle-mute').run();
    expect(mockSetVolume).toHaveBeenCalledWith(0);
  });
});

describe('queue commands', () => {
  it('show-queue navigates to the queue route', () => {
    byId('show-queue').run();
    expect(mockGoto).toHaveBeenCalledWith('/queue');
  });

  it('clear-queue calls player.clearQueue', () => {
    byId('clear-queue').run();
    expect(mockClearQueue).toHaveBeenCalledTimes(1);
  });
});

describe('sync commands', () => {
  it('sync-library runs the incremental sync', () => {
    byId('sync-library').run();
    expect(mockRunSync).toHaveBeenCalledTimes(1);
    expect(mockRunFullSync).not.toHaveBeenCalled();
  });

  it('full-resync runs the full sync', () => {
    byId('full-resync').run();
    expect(mockRunFullSync).toHaveBeenCalledTimes(1);
    expect(mockRunSync).not.toHaveBeenCalled();
  });
});

describe('commands deliberately absent', () => {
  it('fuzzy search for a missing surface finds nothing (no podcast/radio/lyrics UI)', () => {
    // Verified against the codebase: there is no podcast, radio, lyrics or
    // gapless surface for a command to drive — so none may appear.
    expect(rankCommands('podcast', COMMANDS)).toEqual([]);
    expect(rankCommands('radio', COMMANDS)).toEqual([]);
    expect(rankCommands('lyrics', COMMANDS)).toEqual([]);
  });
});

describe('command list matches the implemented set (ticket 32)', () => {
  it('exposes exactly the verified commands — no stubs, no omissions', () => {
    // A QA gate, not a snapshot: adding a command here means it was verified
    // against a real route/player/sync API, and removing one means the surface
    // it drove is gone. Either way the list and the codebase must move together.
    expect(COMMANDS.map((c) => c.id).sort((a, b) => a.localeCompare(b))).toEqual([
      'clear-queue',
      'focus-search',
      'full-resync',
      'go-browse',
      'go-diagnostics',
      'go-downloads',
      'go-folders',
      'go-home',
      'go-playlists',
      'go-settings',
      'next-track',
      'previous-track',
      'show-queue',
      'sync-library',
      'toggle-mute',
      'toggle-play',
      'toggle-repeat',
      'toggle-shuffle',
    ]);
  });
});
