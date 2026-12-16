// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, fireEvent, waitFor } from '@testing-library/svelte';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

const {
  mockPlayTrack,
  mockAddToQueue,
  mockPlayNextInQueue,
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
  mockPlayNextInQueue: vi.fn(),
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
      playNextInQueue: mockPlayNextInQueue,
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
import TrackRowMenuHarness from './TrackRowMenuHarness.svelte';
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

describe('TrackRow mobile row grid (P0-7 generalized)', () => {
  afterEach(() => {
    cleanup();
  });

  it('always renders the base grid — the mobile template is CSS-only, no modifier class', () => {
    render(TrackRow, { props: { track: makeTrack(), index: 0, queue: [] } });
    const row = document.querySelector('.track-row-grid')!;
    expect(row).toBeInTheDocument();
    // The playlist-only opt-in is gone: below 768px EVERY row — and the
    // album header, which shares the class — switches templates together.
    expect(row.className).not.toContain('--compact');
  });

  it('surfaces the duration in the subtitle (the column it loses below 768px)', () => {
    render(TrackRow, { props: { track: makeTrack(), index: 0, queue: [] } });
    // 180s → "3:00"; shown only below 768px by CSS (source order pinned next).
    expect(screen.getByText('Test Artist')).toBeInTheDocument();
    expect(document.querySelector('.track-row-sub-duration')?.textContent).toContain('3:00');
  });

  it('declares the sub-duration base rule BEFORE the media rule (source-order contract)', () => {
    // jsdom applies no media queries, so computed style can't catch this
    // class of bug — and textContent can't either: the span is in the DOM
    // while CSS hides it. At ≤767.98px both rules match, so whichever
    // comes later wins; a trailing base `display: none` silently hid the
    // duration on every row (grid column hidden in app.css's mobile block
    // + subtitle replacement losing the order tie = no duration anywhere).
    const src = readFileSync(
      resolve(process.cwd(), 'src/lib/components/Library/TrackRow.svelte'),
      'utf8',
    );
    const rules = [...src.matchAll(/\.track-row-sub-duration\s*\{[^}]*\}/g)].map((m) => m[0]);
    expect(rules).toHaveLength(2);
    expect(rules[0]).toContain('display: none');
    expect(rules[1]).toContain('display: inline');
  });

  it('app.css keeps the desktop literal and media-scopes the 3-column template onto the base class', () => {
    const css = readFileSync(resolve(process.cwd(), 'src/app.css'), 'utf8');
    // Desktop literal untouched — the album header row depends on it.
    expect(css).toMatch(
      /\.track-row-grid\s*\{[^}]*grid-template-columns: 2rem minmax\(0, 1fr\) 3\.75rem 4\.75rem;/,
    );
    // Mobile rule targets the BASE class (header + rows move together) with
    // the 3-column template and the shared padding.
    const mobile =
      css.match(/@media \(max-width: 767\.98px\)\s*\{[\s\S]*?\.track-row-grid\s*\{[^}]*\}/)?.[0] ?? '';
    expect(mobile).toContain('grid-template-columns: 1.5rem minmax(0, 1fr) 4.75rem');
    expect(mobile).toContain('padding-inline: 0.75rem');
    // The dropped Duration column and the album header's Time + spacer cell
    // drop together — otherwise the spacer re-flows into a phantom row.
    expect(css).toMatch(/\.track-row-duration,\s*\.track-row-time\s*\{\s*display: none;/);
    // Dead modifier fully removed from both files.
    expect(css).not.toContain('track-row-grid--compact');
    const src = readFileSync(
      resolve(process.cwd(), 'src/lib/components/Library/TrackRow.svelte'),
      'utf8',
    );
    expect(src).not.toContain('track-row-grid--compact');
  });

  it('below md the ⋯ is the one persistent action cluster (narrow-window reachability)', () => {
    const src = readFileSync(
      resolve(process.cwd(), 'src/lib/components/Library/TrackRow.svelte'),
      'utf8',
    );
    // The fine-pointer hide must be overridden for grid rows below md, or a
    // narrow desktop window loses every control that lives in the menu —
    // including the playlist's reorder — while the side cluster is hidden.
    expect(src).toContain('.track-row-grid .overflow-toggle');
    expect(src).toContain('.track-row-grid .row-actions');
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

describe('TrackRow row-menu injection (playlist fold below md)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockGetPlaylists.mockResolvedValue([]);
    currentTrackId = null;
    isPlaying = false;
  });

  afterEach(() => {
    cleanup();
  });

  it('renders injected items in the overflow menu alongside the built-ins', async () => {
    render(TrackRowMenuHarness, { props: { track: makeTrack(), onAction: vi.fn() } });
    await fireEvent.click(screen.getByRole('button', { name: 'More actions for Test Song' }));

    // Built-ins stay, caller's items append — one menu, one ⋯ button.
    expect(screen.getByRole('menuitem', { name: 'View track details' })).toBeInTheDocument();
    expect(screen.getByRole('menuitem', { name: 'Move up' })).toBeInTheDocument();
    expect(screen.getByRole('menuitem', { name: 'Remove from playlist' })).toBeInTheDocument();
  });

  it('an injected item closes the menu before running its action', async () => {
    const onAction = vi.fn();
    render(TrackRowMenuHarness, { props: { track: makeTrack(), onAction } });
    await fireEvent.click(screen.getByRole('button', { name: 'More actions for Test Song' }));

    await fireEvent.click(screen.getByRole('menuitem', { name: 'Move up' }));

    expect(onAction).toHaveBeenCalledWith('move-up');
    // The close callback ran first: no orphaned popup survives its command
    // (the page's moveTrack is async — the menu must not wait for it).
    expect(screen.queryByRole('menu')).not.toBeInTheDocument();
  });

  it('without the snippet the menu stays exactly the built-ins', async () => {
    render(TrackRow, { props: { track: makeTrack(), index: 0, queue: [] } });
    await fireEvent.click(screen.getByRole('button', { name: 'More actions for Test Song' }));

    // Play next · Add to queue · Add to playlist · More like this · View album · View artist · View track details
    expect(screen.getAllByRole('menuitem')).toHaveLength(7);
  });

  it('invokes playNextInQueue when Play next is clicked', async () => {
    const track = makeTrack();
    render(TrackRow, { props: { track, index: 0, queue: [] } });
    await fireEvent.click(screen.getByRole('button', { name: 'Queue Test Song next' }));

    expect(mockPlayNextInQueue).toHaveBeenCalledWith(track);
  });
});
