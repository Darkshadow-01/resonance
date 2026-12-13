// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { tick } from 'svelte';
import { render, screen, cleanup, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';

const { mockGetPlaylists, mockGetPlaylistTracks } = vi.hoisted(() => ({
  mockGetPlaylists: vi.fn(),
  mockGetPlaylistTracks: vi.fn(),
}));

vi.mock('$app/stores', () => ({
  page: {
    subscribe(run: (value: unknown) => void) {
      run({ url: new URL('http://localhost/playlist/pl-1'), params: { id: 'pl-1' } });
      return () => {};
    },
  },
}));
vi.mock('$app/navigation', () => ({ goto: vi.fn() }));

vi.mock('$lib/services/queries', () => ({
  getPlaylists: mockGetPlaylists,
  getPlaylistTracks: mockGetPlaylistTracks,
}));
vi.mock('$lib/services/offline-outbox', () => ({ registerPlaylistSnapshot: vi.fn() }));
vi.mock('$lib/services/playlists', () => ({
  renamePlaylist: vi.fn(),
  deletePlaylist: vi.fn(),
  removeTrackFromPlaylist: vi.fn(),
  reorderPlaylist: vi.fn(),
  addTrackToPlaylist: vi.fn(),
}));
// TrackRow (imported by the page) pulls in the star + coverart services.
vi.mock('$lib/services/star', () => ({
  starEntity: vi.fn(),
  unstarEntity: vi.fn(),
  refreshStarred: vi.fn(),
}));
vi.mock('$lib/services/star-queue', () => ({ enqueueStar: vi.fn() }));
vi.mock('$lib/services/coverart', () => ({ getCoverArtUrl: vi.fn(() => null) }));
vi.mock('$lib/stores/auth.svelte', () => ({
  auth: { username: 'alice', serverUrl: 'https://navidrome.example.com', token: 't', salt: 's' },
}));
vi.mock('$lib/stores/player.svelte', () => ({
  player: { currentTrack: null, isPlaying: false, playTrack: vi.fn(), togglePlay: vi.fn() },
}));
vi.mock('$lib/stores/downloads.svelte', () => ({
  downloads: { downloadTrack: vi.fn(), downloadedTracks: [] },
}));
vi.mock('$lib/stores/toast.svelte', () => ({ toast: { showToast: vi.fn() } }));

import PlaylistPage from '../+page.svelte';
// The module is vi.mock'd above; the namespace hands back the same mocks so
// tests can assert calls and seed resolved values.
import * as playlistsService from '$lib/services/playlists';

const playlist = {
  id: 'pl-1',
  name: 'Road Trip',
  owner: 'alice',
  comment: null,
  song_count: 0,
  duration: null,
  created: '2024-01-01',
  cover_art: null,
};

describe('Playlist detail page empty states (sub-item A)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockGetPlaylists.mockResolvedValue([playlist]);
    mockGetPlaylistTracks.mockResolvedValue([]);
  });

  afterEach(() => {
    cleanup();
  });

  it('empty playlist offers a Search for tracks link to the search page', async () => {
    render(PlaylistPage);

    const empty = await screen.findByText('This playlist is empty');
    const status = empty.closest('[role="status"]')!;
    expect(status).not.toBeNull();

    // Real path: search → TrackRow "Add … to playlist" → pick this playlist.
    const link = within(status).getByRole('link', { name: 'Search for tracks' });
    expect(link).toHaveAttribute('href', '/search');
  });

  it('the page keeps its single h1 while the rename form is open', async () => {
    const user = userEvent.setup();
    render(PlaylistPage);
    await screen.findByText('This playlist is empty');

    expect(screen.getAllByRole('heading', { level: 1 })).toHaveLength(1);
    await user.click(screen.getByRole('button', { name: 'Rename playlist' }));

    // The form takes over the visible title, but the h1 it replaces must
    // stay mounted (sr-only): a page with no h1 breaks the heading outline
    // screen reader users navigate by, and two would be no better.
    const headings = screen.getAllByRole('heading', { level: 1 });
    expect(headings).toHaveLength(1);
    expect(headings[0]).toHaveTextContent('Road Trip');
    expect(headings[0]).toHaveClass('sr-only');
    expect(screen.getByLabelText('Playlist name')).toBeInTheDocument();
  });

  it('playlist not found links back to the playlists list', async () => {
    mockGetPlaylists.mockResolvedValue([]);
    render(PlaylistPage);

    const notFound = await screen.findByText('Playlist not found');
    const status = notFound.closest('[role="status"]')!;
    expect(status).not.toBeNull();

    const link = within(status).getByRole('link', { name: 'Back to playlists' });
    expect(link).toHaveAttribute('href', '/playlists');
  });
});

describe('Playlist detail page responsive structure (ticket 29.6)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockGetPlaylists.mockResolvedValue([playlist]);
    mockGetPlaylistTracks.mockResolvedValue([]);
  });

  afterEach(() => cleanup());

  it('the hero stacks below sm so the row never overflows a 390px viewport', async () => {
    render(PlaylistPage);
    await screen.findByText('This playlist is empty');

    const h1 = screen.getByRole('heading', { level: 1 });
    const content = h1.parentElement!;
    const hero = content.parentElement!;

    // Column on mobile, the original row at ≥640px — jsdom computes no
    // layout, so this asserts the responsive classes that drive it.
    expect(hero.className).toContain('flex-col');
    expect(hero.className).toContain('sm:flex-row');
    expect(hero.className).toContain('sm:items-center');
    // Artwork: 128px on mobile, the old 160px from sm up.
    const artwork = hero.querySelector('[class*="w-32"]')!;
    expect(artwork).not.toBeNull();
    expect(artwork.className).toContain('sm:w-40');
    // Long playlist names must be able to shrink beside the artwork.
    expect(content.className).toContain('min-w-0');
  });

  it('the rename form wraps instead of pushing past the viewport edge', async () => {
    const user = userEvent.setup();
    render(PlaylistPage);
    await screen.findByText('This playlist is empty');

    await user.click(screen.getByRole('button', { name: 'Rename playlist' }));

    const input = screen.getByLabelText('Playlist name');
    const form = input.closest('form')!;
    expect(form.className).toContain('flex-wrap');
    expect(input.className).toContain('min-w-0');
    expect(input.className).toContain('flex-1');
  });
});

describe('Smart playlist opens read-only (ticket 36)', () => {
  const smartPlaylist = { ...playlist, name: 'Five Stars', smart: true };

  beforeEach(() => {
    vi.clearAllMocks();
    mockGetPlaylists.mockResolvedValue([playlist]);
    mockGetPlaylistTracks.mockResolvedValue([]);
  });

  afterEach(() => {
    cleanup();
  });

  it('drops rename and delete — a server-derived playlist cannot be mutated from here', async () => {
    mockGetPlaylists.mockResolvedValue([smartPlaylist]);

    render(PlaylistPage);
    await screen.findByRole('heading', { name: 'Five Stars' });

    expect(screen.queryByRole('button', { name: 'Rename playlist' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Delete playlist' })).toBeNull();
    // Playing is not a mutation, so the useful controls stay.
    expect(screen.getByRole('button', { name: 'Play playlist' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Download playlist' })).toBeInTheDocument();
  });

  it('says "Smart" beside the title with a read-only hint', async () => {
    mockGetPlaylists.mockResolvedValue([smartPlaylist]);

    render(PlaylistPage);
    const chip = await screen.findByText('Smart');
    expect(chip).toHaveAttribute('title', expect.stringMatching(/read-only/i));
  });

  it('keeps the full edit surface for an ordinary playlist', async () => {
    mockGetPlaylists.mockResolvedValue([{ ...playlist, name: 'Road Trip' }]);

    render(PlaylistPage);
    await screen.findByRole('heading', { name: 'Road Trip' });

    expect(screen.getByRole('button', { name: 'Rename playlist' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Delete playlist' })).toBeInTheDocument();
    expect(screen.queryByText('Smart')).toBeNull();
  });
});

describe('Playlist row menu fold below md (P0-7 second pass)', () => {
  const tracks = ['Breakwater', 'Sodium Light', 'Bloom'].map((title, i) => ({
    id: `tr-${i + 1}`,
    title,
    album: 'Tidal Rooms',
    artist: 'Aurora Vale',
    track: i + 1,
    year: 2024,
    genre: 'Electronic',
    cover_art: null,
    size: 1024,
    duration: 180 + i,
    bit_rate: 320,
    path: null,
    album_id: 'alb-1',
    artist_id: 'ar-1',
    starred: null,
  }));

  beforeEach(() => {
    vi.clearAllMocks();
    mockGetPlaylists.mockResolvedValue([playlist]);
    mockGetPlaylistTracks.mockResolvedValue(tracks);
  });

  afterEach(() => cleanup());

  it('hides the side cluster below md and shows it from md up (class contract)', async () => {
    render(PlaylistPage);
    await screen.findByText('Breakwater');

    // jsdom applies no media queries, so the responsive classes are the
    // contract — the same pattern ticket 29.6 used for the hero stack.
    // The classes sit on the cluster wrapper that owns all three buttons.
    const up = screen.getByRole('button', { name: 'Move Breakwater up' });
    const cluster = up.parentElement!;
    expect(cluster.className).toContain('hidden');
    expect(cluster.className).toContain('md:flex');
  });

  it('the row ⋯ menu carries Move up / Move down / Remove for an editable playlist', async () => {
    render(PlaylistPage);
    await screen.findByText('Breakwater');

    await userEvent.click(screen.getByRole('button', { name: 'More actions for Breakwater' }));

    // First row: Move up is present but disabled (already at the top).
    expect(screen.getByRole('menuitem', { name: 'Move up' })).toBeDisabled();
    expect(screen.getByRole('menuitem', { name: 'Move down' })).toBeEnabled();
    expect(screen.getByRole('menuitem', { name: 'Remove from playlist' })).toBeEnabled();
  });

  it('Move down from the row menu reorders through the same path as the buttons', async () => {
    vi.mocked(playlistsService.reorderPlaylist).mockResolvedValue(true);
    render(PlaylistPage);
    await screen.findByText('Breakwater');

    await userEvent.click(screen.getByRole('button', { name: 'More actions for Breakwater' }));
    await userEvent.click(screen.getByRole('menuitem', { name: 'Move down' }));

    expect(playlistsService.reorderPlaylist).toHaveBeenCalledWith('pl-1', ['tr-2', 'tr-1', 'tr-3']);
    // The menu closes itself even though reorderPlaylist is async.
    expect(screen.queryByRole('menu')).not.toBeInTheDocument();
  });

  it('Remove from the row menu removes by index and drops the row', async () => {
    vi.mocked(playlistsService.removeTrackFromPlaylist).mockResolvedValue(true);
    render(PlaylistPage);
    await screen.findByText('Breakwater');

    await userEvent.click(screen.getByRole('button', { name: 'More actions for Breakwater' }));
    await userEvent.click(screen.getByRole('menuitem', { name: 'Remove from playlist' }));

    expect(playlistsService.removeTrackFromPlaylist).toHaveBeenCalledWith('pl-1', 0);
    await screen.findByText('Sodium Light');
    expect(screen.queryByText('Breakwater')).not.toBeInTheDocument();
  });
});

describe('Playlist hero transport parity with the album (item 8)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockGetPlaylists.mockResolvedValue([playlist]);
    mockGetPlaylistTracks.mockResolvedValue([]);
  });

  afterEach(() => cleanup());

  it('carries the same labelled Play + Shuffle pair the album hero renders', async () => {
    render(PlaylistPage);
    await screen.findByText('This playlist is empty');

    const play = screen.getByRole('button', { name: 'Play playlist' });
    // Same geometry the album's hero uses — one shared component, so the two
    // cannot drift (the review found the playlist with an icon-only Play and no
    // Shuffle at all).
    expect(play.className).toContain('rounded-full');
    expect(play.className).toContain('px-6');
    expect(play.className).toContain('py-2.5');
    expect(play).toHaveTextContent('Play');

    const transport = play.parentElement!;
    const shuffle = within(transport).getByRole('button', { name: 'Shuffle play playlist' });
    expect(shuffle).toBeInTheDocument();
    expect(shuffle.className).toContain('rounded-full');
    // Wraps rather than pushing the row past a narrow hero.
    expect(transport.className).toContain('flex-wrap');
  });

  it('Shuffle plays a permutation without mutating the visible order', async () => {
    const rows = ['Breakwater', 'Sodium Light', 'Bloom'].map((title, i) => ({
      id: `tr-${i + 1}`,
      title,
      album: 'Tidal Rooms',
      artist: 'Aurora Vale',
      duration: 180 + i,
      path: null,
      starred: null,
    }));
    mockGetPlaylistTracks.mockResolvedValue(rows);
    render(PlaylistPage);
    await screen.findByText('Breakwater');

    await userEvent.click(screen.getByRole('button', { name: 'Shuffle play playlist' }));

    expect(playlistsService.removeTrackFromPlaylist).not.toHaveBeenCalled();
    // The list is unchanged in the DOM; only the queue was seeded.
    expect(screen.getByText('Breakwater')).toBeInTheDocument();
    expect(screen.getByText('Bloom')).toBeInTheDocument();
  });
});

describe('Playlist drag-and-drop and multi-select batch actions (Rank 6)', () => {
  const tracks = ['Breakwater', 'Sodium Light', 'Bloom', 'Amber'].map((title, i) => ({
    id: `tr-${i + 1}`,
    title,
    album: 'Tidal Rooms',
    artist: 'Aurora Vale',
    track: i + 1,
    year: 2024,
    genre: 'Electronic',
    cover_art: null,
    size: 1024,
    duration: 180 + i,
    bit_rate: 320,
    path: null,
    album_id: 'alb-1',
    artist_id: 'ar-1',
    starred: null,
  }));

  function makeDataTransfer() {
    const store: Record<string, string> = {};
    return {
      effectAllowed: 'all',
      dropEffect: 'none',
      setData: vi.fn((k: string, v: string) => {
        store[k] = v;
      }),
      getData: vi.fn((k: string) => store[k] ?? ''),
    };
  }

  async function dispatchDrag(
    target: Element,
    type: 'dragstart' | 'dragover' | 'drop' | 'dragend',
    dataTransfer: ReturnType<typeof makeDataTransfer>,
    clientY = 0,
  ) {
    const ev = new MouseEvent(type, { bubbles: true, cancelable: true, clientY });
    Object.defineProperty(ev, 'dataTransfer', { value: dataTransfer });
    target.dispatchEvent(ev);
    await tick();
    // Announcements land after the async reorder write resolves.
    await new Promise((resolve) => setTimeout(resolve, 0));
  }

  beforeEach(() => {
    vi.clearAllMocks();
    mockGetPlaylists.mockResolvedValue([{ ...playlist, song_count: tracks.length }]);
    mockGetPlaylistTracks.mockResolvedValue(tracks);
  });

  afterEach(() => cleanup());

  it('reorders via drag-and-drop and announces the updated position', async () => {
    vi.mocked(playlistsService.reorderPlaylist).mockResolvedValue(true);
    render(PlaylistPage);
    await screen.findByText('Breakwater');

    const list = screen.getByRole('list', { name: 'Playlist tracks' });
    const draggables = list.querySelectorAll<HTMLElement>('[draggable="true"]');
    expect(draggables).toHaveLength(4);

    vi.spyOn(draggables[2]!, 'getBoundingClientRect').mockReturnValue({
      top: 100,
      height: 50,
      bottom: 150,
      left: 0,
      right: 500,
      width: 500,
      x: 0,
      y: 100,
      toJSON: () => {},
    });

    const dt = makeDataTransfer();
    await dispatchDrag(draggables[0]!, 'dragstart', dt, 10);
    await dispatchDrag(draggables[2]!, 'dragover', dt, 140);
    await dispatchDrag(draggables[2]!, 'drop', dt, 140);

    expect(playlistsService.reorderPlaylist).toHaveBeenCalledWith('pl-1', [
      'tr-2',
      'tr-3',
      'tr-1',
      'tr-4',
    ]);
    expect(screen.getByRole('status')).toHaveTextContent(
      'Moved Breakwater from position 1 to 3 of 4.',
    );
  });

  it('supports Shift+click multi-select, batch move, and descending batch removal', async () => {
    const user = userEvent.setup();
    vi.mocked(playlistsService.reorderPlaylist).mockResolvedValue(true);
    vi.mocked(playlistsService.removeTrackFromPlaylist).mockResolvedValue(true);
    render(PlaylistPage);
    await screen.findByText('Breakwater');

    await user.click(screen.getByRole('checkbox', { name: 'Select Sodium Light' }));
    await user.keyboard('{Shift>}');
    await user.click(screen.getByRole('checkbox', { name: 'Select Amber' }));
    await user.keyboard('{/Shift}');

    const batchBar = screen.getByRole('region', { name: 'Playlist selection actions' });
    expect(within(batchBar).getByText('3 selected')).toBeInTheDocument();

    await user.click(within(batchBar).getByRole('button', { name: 'Move selected tracks to top' }));
    expect(playlistsService.reorderPlaylist).toHaveBeenCalledWith('pl-1', [
      'tr-2',
      'tr-3',
      'tr-4',
      'tr-1',
    ]);
    expect(screen.getByRole('status')).toHaveTextContent('Moved 3 tracks to top of playlist.');

    // Clear, select first and last in current order [tr-2, tr-3, tr-4, tr-1], then remove
    await user.click(within(batchBar).getByRole('button', { name: 'Clear selection' }));
    expect(screen.queryByRole('region', { name: 'Playlist selection actions' })).toBeNull();

    await user.click(screen.getByRole('checkbox', { name: 'Select Sodium Light' }));
    await user.click(screen.getByRole('checkbox', { name: 'Select Breakwater' }));
    await user.click(screen.getByRole('button', { name: 'Remove selected tracks from playlist' }));

    expect(vi.mocked(playlistsService.removeTrackFromPlaylist).mock.calls).toEqual([
      ['pl-1', 3],
      ['pl-1', 0],
    ]);
    expect(screen.queryByText('Breakwater')).not.toBeInTheDocument();
    expect(screen.queryByText('Sodium Light')).not.toBeInTheDocument();
    expect(screen.getByRole('status')).toHaveTextContent('Removed 2 tracks. 2 tracks remaining.');
  });

  it('hides drag-and-drop and multi-select controls on read-only smart playlists', async () => {
    mockGetPlaylists.mockResolvedValue([{ ...playlist, smart: true, song_count: tracks.length }]);
    render(PlaylistPage);
    await screen.findByText('Breakwater');

    expect(screen.queryByRole('checkbox')).toBeNull();
    expect(screen.queryByRole('region', { name: 'Playlist selection actions' })).toBeNull();
    const list = screen.getByRole('list', { name: 'Playlist tracks' });
    expect(list.querySelectorAll('[draggable="true"]')).toHaveLength(0);
  });
});
