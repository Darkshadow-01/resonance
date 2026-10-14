// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, fireEvent, waitFor } from '@testing-library/svelte';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

const {
  mockPlayTrack,
  mockAddToQueue,
  mockGetPlaylists,
  mockAddTrackToPlaylist,
  mockTogglePlay,
  mockSetVolume,
  mockPlayNext,
  mockPlayPrevious,
  mockPlayMoreLikeThis,
  mockSetRating,
} = vi.hoisted(() => ({
  mockPlayTrack: vi.fn(),
  mockAddToQueue: vi.fn(),
  mockGetPlaylists: vi.fn().mockResolvedValue([]),
  mockAddTrackToPlaylist: vi.fn().mockResolvedValue(undefined),
  mockTogglePlay: vi.fn(),
  mockSetVolume: vi.fn(),
  mockPlayNext: vi.fn(),
  mockPlayPrevious: vi.fn(),
  mockPlayMoreLikeThis: vi.fn().mockResolvedValue(undefined),
  mockSetRating: vi.fn().mockResolvedValue({ source: 'server', rating: 4 }),
}));

let currentTrackId: string | null = null;
let isPlaying = false;

vi.mock('$lib/stores/player.svelte', () => ({
  get player() {
    return {
      get currentTrack() {
        return currentTrackId ? { id: currentTrackId } : null;
      },
      get isPlaying() {
        return isPlaying;
      },
      get volume() {
        return 0.5;
      },
      playTrack: mockPlayTrack,
      addToQueue: mockAddToQueue,
      togglePlay: mockTogglePlay,
      setVolume: mockSetVolume,
      playNext: mockPlayNext,
      playPrevious: mockPlayPrevious,
    };
  },
}));

vi.mock('$lib/stores/auth.svelte', () => ({
  auth: {
    serverUrl: 'https://navidrome.example.com',
    token: 'testtoken',
    salt: 'testsalt',
    // RatingStars refuses to write without a signed-in server.
    isAuthenticated: true,
  },
}));

vi.mock('$lib/services/coverart', () => ({
  getCoverArtUrl: vi.fn(() => null),
  handleImageError: vi.fn(),
}));

vi.mock('$lib/utils/format', () => ({
  formatDuration: vi.fn(
    (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`,
  ),
}));

vi.mock('$lib/stores/downloads.svelte', () => ({
  downloads: { downloadedTracks: [] },
}));

vi.mock('$lib/components/Common/StarButton.svelte', () => ({
  default: function StubStarButton() {
    return { $$render: () => '' };
  },
}));

vi.mock('$lib/services/queries', () => ({
  getPlaylists: (...args: unknown[]) => mockGetPlaylists(...args),
}));

vi.mock('$lib/services/playlists', () => ({
  addTrackToPlaylist: (...args: unknown[]) => mockAddTrackToPlaylist(...args),
}));
vi.mock('$lib/services/more_like_this', () => ({
  playMoreLikeThis: (...args: unknown[]) => mockPlayMoreLikeThis(...args),
}));

vi.mock('$lib/services/rating', () => ({
  setRating: (...args: unknown[]) => mockSetRating(...args),
  enqueueRating: vi.fn().mockResolvedValue(undefined),
}));

vi.mock('$lib/stores/toast.svelte', () => ({
  toast: { showToast: vi.fn() },
}));

vi.mock('$app/navigation', () => ({
  goto: vi.fn(),
}));

import TrackRow from '../TrackRow.svelte';
import { initKeyboardShortcuts } from '$lib/services/keyboardShortcuts';
import { goto } from '$app/navigation';

function makeTrack(overrides: Record<string, unknown> = {}) {
  return {
    id: 't1',
    title: 'Test Song',
    album: 'Test Album',
    artist: 'Test Artist',
    track: 1,
    year: 2024,
    genre: 'Rock',
    cover_art: null,
    size: 1024,
    duration: 180,
    bit_rate: 320,
    path: null,
    album_id: 'album-1',
    artist_id: 'artist-1',
    starred: null,
    ...overrides,
  };
}

describe('TrackRow', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockGetPlaylists.mockResolvedValue([]);
    mockAddTrackToPlaylist.mockResolvedValue(undefined);
    currentTrackId = null;
    isPlaying = false;
  });

  afterEach(() => {
    cleanup();
  });

  it('renders track title and artist', () => {
    render(TrackRow, { props: { track: makeTrack(), index: 0, queue: [] } });
    expect(screen.getByText('Test Song')).toBeInTheDocument();
    expect(screen.getByText('Test Artist')).toBeInTheDocument();
  });

  it('clicking the row calls playTrack', async () => {
    render(TrackRow, { props: { track: makeTrack(), index: 0, queue: [] } });
    const row = screen.getByRole('button', { name: /^Play Test Song/ });
    await fireEvent.click(row);
    expect(mockPlayTrack).toHaveBeenCalled();
  });

  it("the play control's accessible name carries title, artist, album and duration", () => {
    render(TrackRow, { props: { track: makeTrack(), index: 0, queue: [] } });
    // One control per row — the name is the only thing a screen reader hears,
    // so it has to identify the track the way the visible text does.
    const row = screen.getByRole('button', {
      name: 'Play Test Song, Test Artist, Test Album, 3:00',
    });
    // …and the same string is the hover tooltip for the truncated title line.
    expect(row).toHaveAttribute('title', 'Test Song, Test Artist, Test Album, 3:00');
    // The star and the menu live outside the play control: no nested
    // interactive elements (the old role="button" row had both inside it).
    expect(row.querySelector('button, a, [role="button"]')).toBeNull();
  });

  it('renders add-to-queue button', () => {
    render(TrackRow, { props: { track: makeTrack(), index: 0, queue: [] } });
    expect(screen.getByRole('button', { name: 'Add Test Song to queue' })).toBeInTheDocument();
  });

  it('clicking add-to-queue calls addToQueue and not playTrack', async () => {
    render(TrackRow, { props: { track: makeTrack(), index: 0, queue: [] } });
    const addBtn = screen.getByRole('button', { name: 'Add Test Song to queue' });
    await fireEvent.click(addBtn);
    expect(mockAddToQueue).toHaveBeenCalledTimes(1);
    expect(mockPlayTrack).not.toHaveBeenCalled();
  });

  it('renders add-to-playlist button', () => {
    render(TrackRow, { props: { track: makeTrack(), index: 0, queue: [] } });
    expect(screen.getByRole('button', { name: 'Add Test Song to playlist' })).toBeInTheDocument();
  });

  it('opening playlist menu loads playlists and adds track', async () => {
    mockGetPlaylists.mockResolvedValueOnce([{ id: 'pl-1', name: 'Road Trip' }]);
    render(TrackRow, { props: { track: makeTrack(), index: 0, queue: [] } });
    const menuBtn = screen.getByRole('button', { name: 'Add Test Song to playlist' });
    await fireEvent.click(menuBtn);
    const item = await screen.findByRole('menuitem', { name: 'Road Trip' });
    await fireEvent.click(item);
    expect(mockAddTrackToPlaylist).toHaveBeenCalledWith('pl-1', 't1');
  });

  it('overflow "More like this" hands this track to the shared helper (ticket 34)', async () => {
    render(TrackRow, { props: { track: makeTrack(), index: 0, queue: [] } });
    await fireEvent.click(screen.getByRole('button', { name: 'More actions for Test Song' }));

    await fireEvent.click(screen.getByRole('menuitem', { name: 'More like this' }));

    expect(mockPlayMoreLikeThis).toHaveBeenCalledTimes(1);
    expect(mockPlayMoreLikeThis).toHaveBeenCalledWith('t1');
    // It closes the menu like every other action item.
    expect(screen.queryByRole('menuitem', { name: 'More like this' })).not.toBeInTheDocument();
  });

  it('keeps the playlist item focusable while the add is in flight', async () => {
    let finishAdd: (value: unknown) => void = () => {};
    mockAddTrackToPlaylist.mockReturnValueOnce(
      new Promise<void>((resolve) => {
        finishAdd = () => resolve();
      }),
    );
    mockGetPlaylists.mockResolvedValueOnce([{ id: 'pl-1', name: 'Road Trip' }]);
    render(TrackRow, { props: { track: makeTrack(), index: 0, queue: [] } });
    await fireEvent.click(screen.getByRole('button', { name: 'Add Test Song to playlist' }));
    const item = await screen.findByRole('menuitem', { name: 'Road Trip' });
    item.focus();

    await fireEvent.click(item);

    // aria-disabled, not disabled: a native `disabled` would drop the keyboard
    // user's focus out of the open menu mid-add. `addToPlaylist` guards
    // re-entry itself, so the control stays in the tab order.
    expect(item).toHaveAttribute('aria-disabled', 'true');
    expect(item).not.toBeDisabled();
    expect(document.activeElement).toBe(item);
    expect(mockAddTrackToPlaylist).toHaveBeenCalledTimes(1);

    finishAdd();
    await waitFor(() => expect(screen.queryByRole('menu')).not.toBeInTheDocument());
  });

  it('quick actions are revealed on keyboard focus, not hover alone', () => {
    // P0-8: opacity-0 buttons used to be tabbable but never became visible.
    const source = readFileSync(
      resolve(process.cwd(), 'src/lib/components/Library/TrackRow.svelte'),
      'utf8',
    );
    expect(source).toContain('focus-visible:opacity-100');
    expect(source.match(/focus-visible:opacity-100/g)?.length).toBeGreaterThanOrEqual(2);
  });
});

describe('TrackRow touch overflow (P0-8)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockGetPlaylists.mockResolvedValue([]);
    mockAddTrackToPlaylist.mockResolvedValue(undefined);
    currentTrackId = null;
    isPlaying = false;
  });

  afterEach(() => {
    cleanup();
  });

  it('renders a persistent overflow button with menu semantics', () => {
    render(TrackRow, { props: { track: makeTrack(), index: 0, queue: [] } });
    const overflow = screen.getByRole('button', { name: 'More actions for Test Song' });
    expect(overflow).toHaveAttribute('aria-haspopup', 'menu');
    expect(overflow).toHaveAttribute('aria-expanded', 'false');
  });

  it('overflow menu exposes queue + playlist actions and toggles aria-expanded', async () => {
    render(TrackRow, { props: { track: makeTrack(), index: 0, queue: [] } });
    const overflow = screen.getByRole('button', { name: 'More actions for Test Song' });

    await fireEvent.click(overflow);
    expect(overflow).toHaveAttribute('aria-expanded', 'true');
    expect(screen.getByRole('menuitem', { name: 'Add to queue' })).toBeInTheDocument();
    expect(screen.getByRole('menuitem', { name: 'Add to playlist' })).toBeInTheDocument();

    await fireEvent.click(screen.getByRole('menuitem', { name: 'Add to queue' }));
    expect(mockAddToQueue).toHaveBeenCalledTimes(1);
    expect(mockPlayTrack).not.toHaveBeenCalled();
    // Menu closed itself after acting.
    expect(screen.queryByRole('menuitem', { name: 'Add to queue' })).not.toBeInTheDocument();
    expect(overflow).toHaveAttribute('aria-expanded', 'false');
  });

  it('overflow "Add to playlist" hands off to the playlist picker', async () => {
    mockGetPlaylists.mockResolvedValueOnce([{ id: 'pl-1', name: 'Road Trip' }]);
    render(TrackRow, { props: { track: makeTrack(), index: 0, queue: [] } });

    await fireEvent.click(screen.getByRole('button', { name: 'More actions for Test Song' }));
    await fireEvent.click(screen.getByRole('menuitem', { name: 'Add to playlist' }));

    const item = await screen.findByRole('menuitem', { name: 'Road Trip' });
    await fireEvent.click(item);
    expect(mockAddTrackToPlaylist).toHaveBeenCalledWith('pl-1', 't1');
  });

  it('Escape closes the overflow menu and restores focus to the trigger', async () => {
    render(TrackRow, { props: { track: makeTrack(), index: 0, queue: [] } });
    const overflow = screen.getByRole('button', { name: 'More actions for Test Song' });

    await fireEvent.click(overflow);
    expect(screen.getByRole('menu')).toBeInTheDocument();

    const menu = screen.getByRole('menu');
    await fireEvent.keyDown(menu, { key: 'Escape' });
    expect(screen.queryByRole('menu')).not.toBeInTheDocument();
    expect(overflow).toHaveFocus();
  });

  it('clicking outside closes an open overflow menu', async () => {
    render(TrackRow, { props: { track: makeTrack(), index: 0, queue: [] } });
    await fireEvent.click(screen.getByRole('button', { name: 'More actions for Test Song' }));
    expect(screen.getByRole('menu')).toBeInTheDocument();

    await fireEvent.click(document.body);
    expect(screen.queryByRole('menu')).not.toBeInTheDocument();
  });

  it('the playlist picker still keeps aria-haspopup/aria-expanded on its trigger', () => {
    render(TrackRow, { props: { track: makeTrack(), index: 0, queue: [] } });
    const playlistBtn = screen.getByRole('button', { name: 'Add Test Song to playlist' });
    expect(playlistBtn).toHaveAttribute('aria-haspopup', 'menu');
    expect(playlistBtn).toHaveAttribute('aria-expanded', 'false');
  });

  it('media-gates exactly one action cluster per pointer capability', () => {
    const source = readFileSync(
      resolve(process.cwd(), 'src/lib/components/Library/TrackRow.svelte'),
      'utf8',
    );
    // Fine pointer: the ⋯ disappears; hover reveal stays an enhancement.
    expect(source).toContain('@media (hover: hover) and (pointer: fine)');
    // Coarse pointer / no-hover: the quick actions leave the a11y tree so
    // they can never be invisible-but-tappable again.
    expect(source).toContain('@media (pointer: coarse), (hover: none)');
    // Real 44px box, not a halo (would collide with StarButton's halo).
    expect(source).toContain('min-height: 2.75rem');
    expect(source).toContain('min-width: 2.75rem');
  });
});

describe('TrackRow compact grid (P0-7)', () => {
  afterEach(() => {
    cleanup();
  });

  it('applies the compact modifier only when asked (album header parity)', () => {
    const plain = render(TrackRow, { props: { track: makeTrack(), index: 0, queue: [] } });
    const plainRow = plain.container.querySelector('.track-row-grid');
    expect(plainRow).not.toHaveClass('track-row-grid--compact');
    cleanup();

    const compact = render(TrackRow, {
      props: { track: makeTrack(), index: 0, queue: [], compact: true },
    });
    expect(compact.container.querySelector('.track-row-grid--compact')).toBeInTheDocument();
  });

  it('surfaces the duration in the subtitle for compact rows', () => {
    render(TrackRow, {
      props: { track: makeTrack(), index: 0, queue: [], compact: true },
    });
    // 180s → "3:00"; the sub-duration span is shown only below 768px by CSS.
    expect(screen.getByText('Test Artist')).toBeInTheDocument();
    expect(document.querySelector('.track-row-sub-duration')?.textContent).toContain('3:00');
  });

  it('app.css keeps the desktop contract literal and adds a media-scoped variant', () => {
    const css = readFileSync(resolve(process.cwd(), 'src/app.css'), 'utf8');
    // Desktop literal untouched — the album header row depends on it.
    expect(css).toMatch(
      /\.track-row-grid\s*\{[^}]*grid-template-columns: 2rem minmax\(0, 1fr\) 3\.75rem 4\.75rem;/,
    );
    const variant = css.match(/\.track-row-grid--compact\s*\{[^}]*\}/)?.[0] ?? '';
    expect(variant).toContain('grid-template-columns: 1.5rem minmax(0, 1fr) 4.75rem');
    // The variant must live under the mobile breakpoint only.
    const mediaBlock = css.match(/@media \(max-width: 767\.98px\)\s*\{[^}]*track-row-grid--compact[^@]*/)?.[0] ?? '';
    expect(mediaBlock).toContain('track-row-grid--compact');
    expect(mediaBlock).toContain('minmax(0, 1fr)');
  });
});

describe('TrackRow with global keyboard shortcuts', () => {
  let cleanupShortcuts: (() => void) | undefined;

  function setActive(el: Element) {
    Object.defineProperty(document, 'activeElement', {
      value: el,
      writable: true,
      configurable: true,
    });
  }

  beforeEach(() => {
    setActive(document.body);
    cleanupShortcuts = initKeyboardShortcuts();
  });

  afterEach(() => {
    cleanupShortcuts?.();
    cleanupShortcuts = undefined;
    cleanup(); // testing-library: the outer describe's afterEach does not cover this block
    setActive(document.body);
  });

  it('Space on a focused row plays the track exactly once and never toggles playback globally', async () => {
    render(TrackRow, { props: { track: makeTrack(), index: 0, queue: [] } });
    const row = screen.getByRole('button', { name: /^Play Test Song/ });
    setActive(row);

    await fireEvent.keyDown(row, { key: ' ', code: 'Space' });

    // One activation only: the row's playTrack must not be followed by the
    // global handler's play/pause toggle.
    expect(mockPlayTrack).toHaveBeenCalledTimes(1);
    expect(mockTogglePlay).not.toHaveBeenCalled();
  });

  it("Space on a row the user hasn't focused still never reaches the global handler", async () => {
    render(TrackRow, { props: { track: makeTrack(), index: 0, queue: [] } });
    const row = screen.getByRole('button', { name: /^Play Test Song/ });
    setActive(document.body);

    await fireEvent.keyDown(row, { key: ' ', code: 'Space' });

    expect(mockPlayTrack).toHaveBeenCalledTimes(1);
    expect(mockTogglePlay).not.toHaveBeenCalled();
  });

  it('Space on a row action button neither plays the row nor toggles playback', async () => {
    render(TrackRow, { props: { track: makeTrack(), index: 0, queue: [] } });
    const addBtn = screen.getByRole('button', { name: 'Add Test Song to queue' });
    setActive(addBtn);

    await fireEvent.keyDown(addBtn, { key: ' ', code: 'Space' });

    expect(mockPlayTrack).not.toHaveBeenCalled();
    expect(mockTogglePlay).not.toHaveBeenCalled();
  });
});

describe('TrackRow rating + deep link (tickets 35 / 36)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockGetPlaylists.mockResolvedValue([]);
    mockAddTrackToPlaylist.mockResolvedValue(undefined);
    mockSetRating.mockResolvedValue({ source: 'server', rating: 4 });
    currentTrackId = null;
    isPlaying = false;
  });

  afterEach(() => {
    cleanup();
    vi.mocked(goto).mockReset();
  });

  it('carries the five-star control for this track inside the overflow menu', async () => {
    render(TrackRow, { props: { track: makeTrack(), index: 0, queue: [] } });
    // Not rendered until the menu opens: the row's action column has no room
    // for five 44px targets, so the menu is the surface.
    expect(screen.queryByRole('group', { name: 'Test Song rating' })).toBeNull();

    await fireEvent.click(screen.getByRole('button', { name: 'More actions for Test Song' }));

    expect(screen.getByRole('group', { name: 'Test Song rating' })).toBeInTheDocument();
    expect(screen.getAllByRole('button', { name: /^Rate Test Song \d star/ })).toHaveLength(5);
  });

  it('rates the track from the row menu', async () => {
    render(TrackRow, { props: { track: makeTrack(), index: 0, queue: [] } });
    await fireEvent.click(screen.getByRole('button', { name: 'More actions for Test Song' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Rate Test Song 4 stars' }));

    await waitFor(() => expect(mockSetRating).toHaveBeenCalledWith('t1', 'track', 4));
    expect(screen.getByRole('button', { name: 'Rate Test Song 4 stars' })).toHaveAttribute(
      'aria-pressed',
      'true',
    );
  });

  it('offers "View track details" and deep-links to the track route', async () => {
    render(TrackRow, { props: { track: makeTrack(), index: 0, queue: [] } });
    await fireEvent.click(screen.getByRole('button', { name: 'More actions for Test Song' }));

    await fireEvent.click(screen.getByRole('menuitem', { name: 'View track details' }));

    expect(goto).toHaveBeenCalledWith('/track/t1');
    // …and the menu closes like every other item.
    expect(screen.queryByRole('menuitem', { name: 'View track details' })).not.toBeInTheDocument();
  });

  it('never offers a smart playlist as a destination (ticket 36)', async () => {
    mockGetPlaylists.mockResolvedValueOnce([
      { id: 'pl-1', name: 'Road Trip', smart: false },
      { id: 'pl-2', name: '5 Stars', smart: true },
    ]);
    render(TrackRow, { props: { track: makeTrack(), index: 0, queue: [] } });

    await fireEvent.click(screen.getByRole('button', { name: 'Add Test Song to playlist' }));

    expect(await screen.findByRole('menuitem', { name: 'Road Trip' })).toBeInTheDocument();
    expect(screen.queryByRole('menuitem', { name: '5 Stars' })).toBeNull();
  });

  it('says so honestly when every playlist on the server is smart', async () => {
    mockGetPlaylists.mockResolvedValueOnce([{ id: 'pl-2', name: '5 Stars', smart: true }]);
    render(TrackRow, { props: { track: makeTrack(), index: 0, queue: [] } });

    await fireEvent.click(screen.getByRole('button', { name: 'Add Test Song to playlist' }));

    // "No playlists yet" would claim the library is empty when it is not.
    expect(await screen.findByText('No editable playlists')).toBeInTheDocument();
    expect(screen.queryByText('No playlists yet')).toBeNull();
  });
});
