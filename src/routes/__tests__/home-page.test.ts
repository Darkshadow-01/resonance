// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { goto } from '$app/navigation';

const {
  mockGetAllAlbums,
  mockGetAllArtists,
  mockGetStarred,
  mockGetDiscoverPicks,
  mockGetAlbumListRemote,
  mockGetRecentlyPlayed,
  mockRunSync,
  mockOnSyncProgress,
  mockRefreshStarred,
  mockPlayTrack,
  mockGetTopSongs,
  mockGetNowPlaying,
  mockGetRandomSongs,
  pageState,
} = vi.hoisted(() => ({
  mockGetAllAlbums: vi.fn(),
  mockGetAllArtists: vi.fn(),
  mockGetStarred: vi.fn(),
  mockGetDiscoverPicks: vi.fn(),
  mockGetAlbumListRemote: vi.fn(),
  mockGetRecentlyPlayed: vi.fn(),
  mockRunSync: vi.fn(),
  mockOnSyncProgress: vi.fn(),
  mockRefreshStarred: vi.fn(),
  mockPlayTrack: vi.fn(),
  mockGetTopSongs: vi.fn(),
  mockGetNowPlaying: vi.fn(),
  mockGetRandomSongs: vi.fn(),
  pageState: { url: 'http://localhost/' },
}));

vi.mock('$app/stores', () => ({
  page: {
    subscribe(run: (value: unknown) => void) {
      run({ url: new URL(pageState.url), params: {} });
      return () => {};
    },
  },
}));

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));

vi.mock('$lib/services/queries', () => ({
  getAllAlbums: mockGetAllAlbums,
  getAllArtists: mockGetAllArtists,
  getStarred: mockGetStarred,
  getDiscoverPicks: mockGetDiscoverPicks,
  getAlbumListRemote: mockGetAlbumListRemote,
  getRecentlyPlayed: mockGetRecentlyPlayed,
  getPlaylists: vi.fn().mockResolvedValue([]),
}));

vi.mock('$lib/services/sync', () => ({
  runSync: mockRunSync,
  onSyncProgress: mockOnSyncProgress,
}));

vi.mock('$lib/services/star', () => ({
  refreshStarred: mockRefreshStarred,
  starEntity: vi.fn(),
  unstarEntity: vi.fn(),
}));

// Ticket 34 discovery surfaces: default to "server did not answer" so every
// pre-existing test renders exactly as before (shelves hidden).
vi.mock('$lib/services/discovery', () => ({
  getTopSongs: mockGetTopSongs,
  getNowPlaying: mockGetNowPlaying,
  getRandomSongs: mockGetRandomSongs,
  getSimilarSongs: vi.fn(),
}));

// Real AuthStore (reactive $state / $derived) so a server switch re-renders;
// its keychain/tauri service dependencies are faked.
vi.mock('$lib/services/auth', () => ({
  loadCredentials: vi.fn().mockResolvedValue(null),
  clearCredentials: vi.fn().mockResolvedValue(undefined),
  updateAuth: vi.fn().mockResolvedValue(undefined),
  listServers: vi.fn().mockResolvedValue([]),
  switchServer: vi.fn().mockResolvedValue(null),
  removeServer: vi.fn().mockResolvedValue(undefined),
  KeychainError: class KeychainError extends Error {},
}));

vi.mock('$lib/stores/player.svelte', () => ({
  player: {
    currentTrack: null,
    isPlaying: false,
    playTrack: mockPlayTrack,
    togglePlay: vi.fn(),
  },
}));
vi.mock('$lib/stores/downloads.svelte', () => ({ downloads: { downloadedTracks: [] } }));
vi.mock('$lib/stores/toast.svelte', () => ({ toast: { showToast: vi.fn() } }));
vi.mock('$lib/services/download', () => ({ downloadAlbumTracks: vi.fn().mockResolvedValue([]) }));
vi.mock('$lib/services/playlists', () => ({ addTrackToPlaylist: vi.fn() }));
vi.mock('$lib/services/star-queue', () => ({ enqueueStar: vi.fn() }));
vi.mock('$lib/services/coverart', () => ({ getCoverArtUrl: vi.fn(() => null) }));

import HomePage from '../+page.svelte';
import { auth } from '$lib/stores/auth.svelte';
import { toast } from '$lib/stores/toast.svelte';

const PAGE_SIZE = 60;

/** Minimal IntersectionObserver stub that records instances so tests can fire them. */
class FakeIntersectionObserver {
  static instances: FakeIntersectionObserver[] = [];
  constructor(
    private cb: (entries: Array<{ isIntersecting: boolean }>) => void,
    _options?: unknown,
  ) {
    FakeIntersectionObserver.instances.push(this);
  }
  observe(_el: Element) {}
  unobserve() {}
  disconnect() {}
  trigger(isIntersecting = true) {
    this.cb([{ isIntersecting }]);
  }
}

function makeArtist(i: number, prefix = 'Artist') {
  return {
    id: `ar-${prefix}-${i}`,
    name: `${prefix} ${i}`,
    album_count: 3,
    cover_art: null,
    starred: null,
  };
}

function makeAlbum(i: number) {
  return {
    id: `alb-${i}`,
    name: `Album ${i}`,
    artist: 'Someone',
    artist_id: 'ar-1',
    song_count: 8,
    duration: 1000,
    created: '2024-01-01',
    cover_art: null,
    year: 2024,
    genre: 'Jazz',
    starred: null,
  };
}

function artistLinks(): HTMLAnchorElement[] {
  return [...document.querySelectorAll('a[href^="/artist/"]')] as HTMLAnchorElement[];
}

describe('Home page', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    pageState.url = 'http://localhost/';
    // Sort/filter prefs persist in localStorage — isolate every test.
    localStorage.clear();

    mockGetAllAlbums.mockResolvedValue([makeAlbum(1)]);
    mockGetAllArtists.mockResolvedValue([]);
    mockGetStarred.mockResolvedValue({ albums: [], artists: [], tracks: [] });
    mockGetDiscoverPicks.mockResolvedValue([]);
    mockGetAlbumListRemote.mockResolvedValue([]);
    mockGetRecentlyPlayed.mockResolvedValue([]);
    mockRunSync.mockResolvedValue(undefined);
    mockOnSyncProgress.mockResolvedValue(() => {});
    mockRefreshStarred.mockResolvedValue(undefined);
    mockGetTopSongs.mockResolvedValue({ source: 'unsupported', tracks: [] });
    mockGetNowPlaying.mockResolvedValue({ source: 'unsupported', entries: [] });
    mockGetRandomSongs.mockResolvedValue({ source: 'unsupported', tracks: [] });

    FakeIntersectionObserver.instances = [];
    vi.stubGlobal('IntersectionObserver', FakeIntersectionObserver);

    // Real (reactive) AuthStore singleton: authenticate for every test.
    auth.isInitialized = true;
    auth.serverUrl = 'https://server-a.example';
    auth.username = 'alice';
    auth.token = 'tok';
    auth.salt = 'salt';
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  describe('empty-state CTAs (sub-item A)', () => {
    it('discover tab offers Sync library and runs sync when clicked', async () => {
      const user = userEvent.setup();
      mockGetAllAlbums.mockResolvedValue([]);
      mockGetAllArtists.mockResolvedValue([]);

      render(HomePage);
      await screen.findByText('Your library is empty');

      // loadLibrary auto-syncs an empty library once on load (async tail).
      // The syncing skeleton hides the empty state until runSync settles.
      await waitFor(() => expect(mockRunSync).toHaveBeenCalledTimes(1));
      await screen.findByText('Your library is empty');

      const status = screen.getByText('Your library is empty').closest('[role="status"]')!;
      await user.click(within(status).getByRole('button', { name: 'Sync library' }));

      expect(mockRunSync).toHaveBeenCalledTimes(2);
    });

    it('albums tab offers Sync library when there are no albums', async () => {
      const user = userEvent.setup();
      pageState.url = 'http://localhost/?tab=albums';
      mockGetAllAlbums.mockResolvedValue([]);
      mockGetAllArtists.mockResolvedValue([]);

      render(HomePage);
      await screen.findByText('No albums found');
      await waitFor(() => expect(mockRunSync).toHaveBeenCalledTimes(1));
      await screen.findByText('No albums found');

      const status = screen.getByText('No albums found').closest('[role="status"]')!;
      await user.click(within(status).getByRole('button', { name: 'Sync library' }));

      expect(mockRunSync).toHaveBeenCalledTimes(2);
    });

    it('artists tab offers Sync library when there are no artists', async () => {
      const user = userEvent.setup();
      pageState.url = 'http://localhost/?tab=artists';
      mockGetAllArtists.mockResolvedValue([]);

      render(HomePage);
      await screen.findByText('No artists found');

      const status = screen.getByText('No artists found').closest('[role="status"]')!;
      await user.click(within(status).getByRole('button', { name: 'Sync library' }));

      // One album exists, so loadLibrary did not auto-sync: this click is the first.
      expect(mockRunSync).toHaveBeenCalledTimes(1);
    });

    it('starred tab offers Browse library linking to the albums tab', async () => {
      pageState.url = 'http://localhost/?tab=starred';

      render(HomePage);
      await screen.findByText('No favorites yet');

      const link = screen.getByRole('link', { name: 'Browse library' });
      expect(link).toHaveAttribute('href', '/?tab=albums');
    });
  });

  describe('artists tab pagination (sub-item E)', () => {
    it('renders the first artists page and fetches it exactly once (no double fetch)', async () => {
      pageState.url = 'http://localhost/?tab=artists';
      mockGetAllArtists.mockResolvedValue(
        Array.from({ length: PAGE_SIZE }, (_, i) => makeArtist(i + 1)),
      );

      render(HomePage);
      await waitFor(() => expect(artistLinks()).toHaveLength(PAGE_SIZE));

      // loadLibrary and the server-switch effect must not both fetch page one.
      expect(mockGetAllArtists).toHaveBeenCalledTimes(1);
      expect(mockGetAllArtists).toHaveBeenCalledWith(PAGE_SIZE, 0, {
        key: 'name',
        dir: 'asc',
      });
      // A full page means there may be more: the sentinel is present.
      await waitFor(() => expect(FakeIntersectionObserver.instances.length).toBeGreaterThan(0));
    });

    it('loads the next page when the sentinel intersects, de-duplicating overlaps', async () => {
      pageState.url = 'http://localhost/?tab=artists';
      const firstPage = Array.from({ length: PAGE_SIZE }, (_, i) => makeArtist(i + 1));
      // Second page overlaps the last row of page one (server data shifting).
      const secondPage = [
        makeArtist(PAGE_SIZE),
        ...Array.from({ length: 10 }, (_, i) => makeArtist(PAGE_SIZE + 1 + i)),
      ];
      mockGetAllArtists
        .mockResolvedValueOnce(firstPage)
        .mockResolvedValueOnce(secondPage)
        .mockResolvedValue([]);

      render(HomePage);
      await waitFor(() => expect(artistLinks()).toHaveLength(PAGE_SIZE));

      const io = FakeIntersectionObserver.instances.at(-1)!;
      io.trigger();

      // 60 + 11 fetched but the overlap row is dropped: 70 unique rows.
      await waitFor(() => expect(artistLinks()).toHaveLength(PAGE_SIZE + 10));
      expect(mockGetAllArtists).toHaveBeenCalledTimes(2);
      expect(mockGetAllArtists).toHaveBeenNthCalledWith(2, PAGE_SIZE, PAGE_SIZE, {
        key: 'name',
        dir: 'asc',
      });

      const names = artistLinks().map((a) => a.getAttribute('href'));
      expect(new Set(names).size).toBe(names.length);
    });

    it('stops requesting pages once the server reports the end of the list', async () => {
      pageState.url = 'http://localhost/?tab=artists';
      mockGetAllArtists
        .mockResolvedValueOnce(Array.from({ length: PAGE_SIZE }, (_, i) => makeArtist(i + 1)))
        .mockResolvedValueOnce([]); // short/empty page → exhausted

      render(HomePage);
      await waitFor(() => expect(artistLinks()).toHaveLength(PAGE_SIZE));

      const io = FakeIntersectionObserver.instances.at(-1)!;
      io.trigger();
      await waitFor(() => expect(mockGetAllArtists).toHaveBeenCalledTimes(2));

      // Sentinel is gone once exhausted; firing the stale observer must not refetch.
      await waitFor(() => {
        expect(document.querySelector('[role="presentation"][aria-hidden="true"]')).toBeNull();
      });
      io.trigger();
      await new Promise((r) => setTimeout(r, 20));
      expect(mockGetAllArtists).toHaveBeenCalledTimes(2);
    });

    it('shows the inline error and Retry recovers when a further page fails', async () => {
      pageState.url = 'http://localhost/?tab=artists';
      mockGetAllArtists
        .mockResolvedValueOnce(Array.from({ length: PAGE_SIZE }, (_, i) => makeArtist(i + 1)))
        .mockRejectedValueOnce(new Error('network'));

      render(HomePage);
      await waitFor(() => expect(artistLinks()).toHaveLength(PAGE_SIZE));

      FakeIntersectionObserver.instances.at(-1)!.trigger();

      const alert = await screen.findByRole('alert');
      expect(alert).toHaveTextContent('Could not load more artists.');
      expect(artistLinks()).toHaveLength(PAGE_SIZE);

      mockGetAllArtists.mockResolvedValue(
        Array.from({ length: PAGE_SIZE }, (_, i) => makeArtist(PAGE_SIZE + 1 + i)),
      );
      const user = userEvent.setup();
      await user.click(within(alert).getByRole('button', { name: 'Retry' }));

      await waitFor(() => expect(artistLinks()).toHaveLength(PAGE_SIZE * 2));
      expect(screen.queryByRole('alert')).not.toBeInTheDocument();
    });

    it('shows an empty state with a working Retry when the first page fails', async () => {
      pageState.url = 'http://localhost/?tab=artists';
      mockGetAllArtists.mockRejectedValueOnce(new Error('boom'));

      render(HomePage);
      await screen.findByText('Artists could not be loaded');

      const status = screen.getByText('Artists could not be loaded').closest('[role="status"]')!;
      mockGetAllArtists.mockResolvedValue([makeArtist(1), makeArtist(2)]);

      const user = userEvent.setup();
      await user.click(within(status).getByRole('button', { name: 'Retry' }));

      await waitFor(() => expect(artistLinks()).toHaveLength(2));
      expect(screen.queryByText('Artists could not be loaded')).not.toBeInTheDocument();
    });

    it('clears and reloads the artists list when the active server changes', async () => {
      pageState.url = 'http://localhost/?tab=artists';
      mockGetAllArtists
        .mockResolvedValueOnce([makeArtist(1, 'ServerA'), makeArtist(2, 'ServerA')])
        .mockResolvedValueOnce([makeArtist(1, 'ServerB')]);

      render(HomePage);
      await waitFor(() => expect(artistLinks()).toHaveLength(2));
      expect(screen.getByText('ServerA 1')).toBeInTheDocument();

      // Server switch (ADR-0003): previous server's rows must never linger.
      auth.serverUrl = 'https://server-b.example';
      auth.username = 'bob';

      await waitFor(() => expect(artistLinks()).toHaveLength(1));
      expect(screen.getByText('ServerB 1')).toBeInTheDocument();
      expect(screen.queryByText('ServerA 1')).not.toBeInTheDocument();
      expect(mockGetAllArtists).toHaveBeenCalledTimes(2);
      expect(mockGetAllArtists).toHaveBeenNthCalledWith(2, PAGE_SIZE, 0, {
        key: 'name',
        dir: 'asc',
      });
    });
  });

  describe('virtualization (ticket 30)', () => {
    it('windows the artists grid — a 1000-artist library mounts a bounded slice', async () => {
      pageState.url = 'http://localhost/?tab=artists';
      mockGetAllArtists.mockResolvedValue(
        Array.from({ length: 1000 }, (_, i) => makeArtist(i + 1)),
      );

      render(HomePage);
      await waitFor(() => expect(artistLinks().length).toBeGreaterThan(0));

      // The grid steps in whole lines (5 cards each) — the window paints a
      // fraction of the library, not all 1000 cards.
      expect(artistLinks().length).toBeLessThan(200);

      // A11y contract: the windowed list still announces the FULL set size.
      const list = screen.getByRole('list', { name: 'Artists' });
      const firstRow = within(list).getAllByRole('listitem')[0];
      expect(firstRow).toHaveAttribute('aria-setsize', '1000');
      expect(firstRow).toHaveAttribute('aria-posinset', '1');
    });
  });

  describe('sort & filter controls (P1-4)', () => {
    /** Three albums where server order (created desc) ≠ title order. */
    function albumFixture() {
      const base = makeAlbum(0);
      return [
        { ...base, id: 'alb-1', name: 'Charlie', created: '2024-05-01', genre: 'Jazz' },
        { ...base, id: 'alb-2', name: 'Alpha', created: '2023-05-01', genre: 'Rock' },
        { ...base, id: 'alb-3', name: 'Bravo', created: '2022-05-01', genre: 'Rock' },
      ];
    }

    function albumLinks(): string[] {
      return [...document.querySelectorAll('a[href^="/album/"]')].map((a) =>
        a.getAttribute('href'),
      ) as string[];
    }

    type SortArg = { key: string; dir: string } | undefined;
    type AlbumFixtureRow = ReturnType<typeof albumFixture>[number];

    function sortRowsLikeSql<T>(rows: T[], sort: SortArg, field: (row: T) => string | number): T[] {
      if (!sort) return rows;
      const dir = sort.dir === 'desc' ? -1 : 1;
      return [...rows].sort((a, b) => {
        const av = field(a);
        const bv = field(b);
        return (av < bv ? -1 : av > bv ? 1 : 0) * dir;
      });
    }

    /**
     * Ticket 31: the grid no longer re-sorts loaded rows — SQL does. The mock
     * therefore plays the server and honours the sort args it is called with,
     * so a wrong/missing sortBy|sortDir shows up as a wrong render order.
     */
    function serveAlbums(rows: AlbumFixtureRow[] = albumFixture()) {
      mockGetAllAlbums.mockImplementation(async (_limit: number, _offset: number, sort?: SortArg) =>
        sortRowsLikeSql(rows, sort, (r) => {
          switch (sort?.key) {
            case 'title':
              return r.name;
            case 'artist':
              return r.artist;
            case 'year':
              return r.year;
            case 'genre':
              return r.genre;
            default:
              return r.created;
          }
        }),
      );
    }

    /** Same server emulation for the artists list (`name` | `albums`). */
    function serveArtists(rows: Array<{ id: string; name: string; album_count: number }>) {
      mockGetAllArtists.mockImplementation(
        async (_limit: number, _offset: number, sort?: SortArg) =>
          sortRowsLikeSql(rows, sort, (r) => (sort?.key === 'albums' ? r.album_count : r.name)),
      );
    }

    it('albums tab shows the sort select and the genre filter', async () => {
      pageState.url = 'http://localhost/?tab=albums';
      mockGetAllAlbums.mockResolvedValue(albumFixture());

      render(HomePage);
      await waitFor(() => expect(albumLinks()).toHaveLength(3));

      expect(screen.getByLabelText('Sort albums')).toBeInTheDocument();
      expect(screen.getByLabelText('Genre')).toBeInTheDocument();
      // Default = server order (date added, desc).
      expect(albumLinks()).toEqual(['/album/alb-1', '/album/alb-2', '/album/alb-3']);
    });

    it('sorting by title re-fetches with sortBy/sortDir and the grid follows', async () => {
      pageState.url = 'http://localhost/?tab=albums';
      serveAlbums();

      render(HomePage);
      await waitFor(() => expect(albumLinks()).toHaveLength(3));
      expect(mockGetAllAlbums).toHaveBeenLastCalledWith(PAGE_SIZE, 0, {
        key: 'added',
        dir: 'desc',
      });

      const user = userEvent.setup();
      await user.selectOptions(screen.getByLabelText('Sort albums'), 'title');
      // The sort rides the query — the client never re-sorts loaded rows.
      await waitFor(() =>
        expect(mockGetAllAlbums).toHaveBeenLastCalledWith(PAGE_SIZE, 0, {
          key: 'title',
          dir: 'asc',
        }),
      );
      await waitFor(() =>
        expect(albumLinks()).toEqual(['/album/alb-2', '/album/alb-3', '/album/alb-1']),
      );

      // Direction toggle flips the same key.
      await user.click(screen.getByRole('button', { name: /Sorted ascending/ }));
      await waitFor(() =>
        expect(mockGetAllAlbums).toHaveBeenLastCalledWith(PAGE_SIZE, 0, {
          key: 'title',
          dir: 'desc',
        }),
      );
      await waitFor(() =>
        expect(albumLinks()).toEqual(['/album/alb-1', '/album/alb-3', '/album/alb-2']),
      );

      // Reset returns to the default (date added, desc = server order).
      const reset = screen.getByRole('button', { name: 'Reset sort albums to default' });
      await user.click(reset);
      await waitFor(() =>
        expect(albumLinks()).toEqual(['/album/alb-1', '/album/alb-2', '/album/alb-3']),
      );
      expect(screen.queryByRole('button', { name: /Reset sort/ })).not.toBeInTheDocument();
    });

    it('genre filter narrows the grid to matching albums', async () => {
      pageState.url = 'http://localhost/?tab=albums';
      mockGetAllAlbums.mockResolvedValue(albumFixture());

      render(HomePage);
      await waitFor(() => expect(albumLinks()).toHaveLength(3));

      const user = userEvent.setup();
      await user.selectOptions(screen.getByLabelText('Genre'), 'Rock');
      await waitFor(() => expect(albumLinks()).toEqual(['/album/alb-2', '/album/alb-3']));
      expect(screen.queryByText('Charlie')).not.toBeInTheDocument();

      // Back to All restores every row.
      await user.selectOptions(screen.getByLabelText('Genre'), '');
      await waitFor(() => expect(albumLinks()).toHaveLength(3));
    });

    it('a stale persisted filter shows the empty state with a working Clear', async () => {
      pageState.url = 'http://localhost/?tab=albums';
      mockGetAllAlbums.mockResolvedValue(albumFixture());
      // Genre not present in the loaded rows (e.g. it vanished on re-sync).
      localStorage.setItem('resonance.filter.home-albums', 'Funk');

      render(HomePage);
      const empty = await screen.findByText('No albums match this filter');
      expect(albumLinks()).toHaveLength(0);

      const user = userEvent.setup();
      const status = empty.closest('[role="status"]')!;
      await user.click(within(status).getByRole('button', { name: 'Clear filter' }));
      await waitFor(() => expect(albumLinks()).toHaveLength(3));
      expect(localStorage.getItem('resonance.filter.home-albums')).toBeNull();
    });

    it('a chosen sort persists across remounts via localStorage', async () => {
      pageState.url = 'http://localhost/?tab=albums';
      serveAlbums();

      const first = render(HomePage);
      await waitFor(() => expect(albumLinks()).toHaveLength(3));
      await userEvent.setup().selectOptions(screen.getByLabelText('Sort albums'), 'title');
      expect(localStorage.getItem('resonance.sort.home-albums')).toBe('title:asc');
      first.unmount();

      render(HomePage);
      await waitFor(() => expect(albumLinks()).toHaveLength(3));
      // Restored choice applies immediately, and the select reflects it.
      expect((screen.getByLabelText('Sort albums') as HTMLSelectElement).value).toBe('title');
      expect(albumLinks()).toEqual(['/album/alb-2', '/album/alb-3', '/album/alb-1']);
    });

    it('artists tab offers a sort select that re-orders the list', async () => {
      pageState.url = 'http://localhost/?tab=artists';
      serveArtists([
        { id: 'ar-z', name: 'Zeta', album_count: 5 },
        { id: 'ar-a', name: 'Alpha', album_count: 2 },
        { id: 'ar-m', name: 'Mid', album_count: 9 },
      ]);

      render(HomePage);
      await waitFor(() => expect(artistLinks()).toHaveLength(3));
      const hrefs = () => artistLinks().map((a) => a.getAttribute('href'));
      // Default: name asc, applied by the "server" from the sort args.
      expect(hrefs()).toEqual(['/artist/ar-a', '/artist/ar-m', '/artist/ar-z']);

      const user = userEvent.setup();
      await user.selectOptions(screen.getByLabelText('Sort artists'), 'albums');
      await waitFor(() =>
        expect(mockGetAllArtists).toHaveBeenLastCalledWith(PAGE_SIZE, 0, {
          key: 'albums',
          dir: 'desc',
        }),
      );
      await waitFor(() =>
        expect(hrefs()).toEqual(['/artist/ar-m', '/artist/ar-z', '/artist/ar-a']),
      );
    });

    it('starred tab renders a sort control per section', async () => {
      pageState.url = 'http://localhost/?tab=starred';
      const base = makeAlbum(0);
      mockGetStarred.mockResolvedValue({
        albums: [{ ...base, id: 'alb-s', name: 'Starred Album', starred: '2024-01-01' }],
        artists: [
          {
            id: 'ar-s',
            name: 'Starred Artist',
            album_count: 1,
            cover_art: null,
            starred: '2024-01-01',
          },
        ],
        tracks: [
          {
            id: 'tr-1',
            title: 'Starred Song',
            album: 'Album',
            artist: 'Someone',
            track: 1,
            year: 2024,
            genre: 'Jazz',
            cover_art: null,
            size: null,
            duration: 100,
            bit_rate: null,
            path: null,
            album_id: 'alb-s',
            artist_id: 'ar-s',
            starred: '2024-01-01',
          },
        ],
      });

      render(HomePage);
      await screen.findByText('Starred Album');
      expect(screen.getByLabelText('Sort favorite albums')).toBeInTheDocument();
      expect(screen.getByLabelText('Sort favorite artists')).toBeInTheDocument();
      expect(screen.getByLabelText('Sort favorite tracks')).toBeInTheDocument();
    });
  });

  describe('sync-failure banner (ticket 05 — no raw backend errors)', () => {
    // Worst-case backend-shaped fixture from the ticket: Rust enum wrapper +
    // credentialed URL. Nothing in this form may reach the DOM.
    const RAW_BACKEND = 'AppError::Network(https://user:pass@host/rest/ping?t=abc)';

    async function clickSync(): Promise<void> {
      const user = userEvent.setup();
      await user.click(await screen.findByRole('button', { name: 'Sync library' }));
    }

    it('never renders the raw backend string — fixed fallback copy instead', async () => {
      mockRunSync.mockImplementation((opts: { onError?: (msg: string) => void }) => {
        opts.onError?.(RAW_BACKEND);
        return Promise.resolve();
      });

      render(HomePage);
      await clickSync();

      const banner = await screen.findByRole('alert');
      expect(banner.textContent).toContain('Unable to update the library');
      expect(banner.textContent).not.toContain(RAW_BACKEND);
      expect(banner.textContent).not.toContain('AppError');
      expect(banner.textContent).not.toContain('user:pass');
      expect(banner.textContent).not.toContain('://');
      expect(banner.textContent).not.toContain('t=abc');
    });

    it('keeps an informative failure sentence with credentials redacted', async () => {
      mockRunSync.mockImplementation((opts: { onError?: (msg: string) => void }) => {
        opts.onError?.('Network error: authentication failed for u=alice&t=deadbeef');
        return Promise.resolve();
      });

      render(HomePage);
      await clickSync();

      const banner = await screen.findByRole('alert');
      expect(banner.textContent).toContain('Network error: authentication failed');
      expect(banner.textContent).toContain('[redacted]');
      expect(banner.textContent).not.toContain('deadbeef');
      expect(banner.textContent).not.toContain('u=alice');
    });

    it('passes fixed client strings through untouched (idempotent sanitization)', async () => {
      mockRunSync.mockImplementation((opts: { onError?: (msg: string) => void }) => {
        opts.onError?.('Network error: Connection failed');
        return Promise.resolve();
      });

      render(HomePage);
      await clickSync();

      const banner = await screen.findByRole('alert');
      expect(banner.textContent).toContain('Network error: Connection failed');
    });
  });

  describe('tablist semantics (issue 28)', () => {
    it('one tab stop: roving tabindex, selected tab owns aria-controls', async () => {
      render(HomePage);
      await screen.findByRole('tablist', { name: 'Browse library' });

      const tabs = screen.getAllByRole('tab');
      expect(tabs.map((t) => t.textContent?.trim())).toEqual([
        'Home',
        'Albums',
        'Artists',
        'Favorites',
      ]);
      expect(tabs[0]).toHaveAttribute('tabindex', '0');
      expect(tabs.slice(1).every((t) => t.getAttribute('tabindex') === '-1')).toBe(true);

      expect(tabs[0]).toHaveAttribute('aria-selected', 'true');
      expect(tabs[1]).toHaveAttribute('aria-selected', 'false');

      // Only the selected tab may point at a panel — the other three panels
      // are not in the DOM, so their aria-controls dangled.
      expect(tabs[0]).toHaveAttribute('aria-controls', 'tab-panel-discover');
      expect(tabs.slice(1).every((t) => !t.hasAttribute('aria-controls'))).toBe(true);

      const panel = document.getElementById('tab-panel-discover');
      expect(panel).toHaveAttribute('role', 'tabpanel');
      expect(panel).toHaveAttribute('aria-labelledby', 'tab-discover');
    });

    it('ArrowRight/ArrowLeft move focus and activate, wrapping at both ends', async () => {
      const user = userEvent.setup();
      render(HomePage);
      await screen.findByRole('tablist', { name: 'Browse library' });
      const tabs = screen.getAllByRole('tab');

      tabs[0].focus();
      await user.keyboard('{ArrowRight}');
      expect(document.activeElement).toBe(tabs[1]);
      expect(goto).toHaveBeenLastCalledWith('/?tab=albums', expect.anything());
      expect(goto).toHaveBeenCalledTimes(1);

      // Back onto the tab that is already selected: focus moves, navigation
      // does not repeat (in the app the URL change has already flipped
      // activeTab; `goto` is a stub here, so the guard is what we can see).
      await user.keyboard('{ArrowLeft}');
      expect(document.activeElement).toBe(tabs[0]);
      expect(goto).toHaveBeenCalledTimes(1);

      // Wraps: left from the first tab lands on the last one.
      await user.keyboard('{ArrowLeft}');
      expect(document.activeElement).toBe(tabs[3]);
      expect(goto).toHaveBeenLastCalledWith('/?tab=starred', expect.anything());
    });

    it('Home/End jump to the ends, arrows are consumed, other keys are not', async () => {
      const user = userEvent.setup();
      render(HomePage);
      await screen.findByRole('tablist', { name: 'Browse library' });
      const tabs = screen.getAllByRole('tab');

      tabs[1].focus();
      await user.keyboard('{End}');
      expect(document.activeElement).toBe(tabs[3]);
      await user.keyboard('{Home}');
      expect(document.activeElement).toBe(tabs[0]);

      // Arrows are preventDefault-ed so the overflow-x strip does not scroll
      // the selection out from under the focused tab; anything else passes.
      const arrow = new KeyboardEvent('keydown', {
        key: 'ArrowRight',
        bubbles: true,
        cancelable: true,
      });
      tabs[0].dispatchEvent(arrow);
      expect(arrow.defaultPrevented).toBe(true);

      const other = new KeyboardEvent('keydown', { key: 'a', bubbles: true, cancelable: true });
      tabs[0].dispatchEvent(other);
      expect(other.defaultPrevented).toBe(false);
    });
  });

  describe('post-connect orientation (ticket 33)', () => {
    it('shows once, records the flag when shown, and never repeats', async () => {
      render(HomePage);
      // beforeEach leaves one album in the library — the card's precondition.
      await screen.findByText('Your library is ready.');

      // Written at show time, not on dismiss: a crash mid-tour still counts.
      expect(localStorage.getItem('resonance.orientation_seen')).toBe('true');

      await userEvent
        .setup()
        .click(screen.getByRole('button', { name: 'Dismiss getting started' }));
      await waitFor(() =>
        expect(screen.queryByText('Your library is ready.')).not.toBeInTheDocument(),
      );

      // A remount (reload, revisit, re-auth) must stay quiet.
      cleanup();
      render(HomePage);
      await screen.findByText('Recently Added');
      expect(screen.queryByText('Your library is ready.')).not.toBeInTheDocument();
    });

    it('offers the three first moves as real links', async () => {
      render(HomePage);
      await screen.findByText('Your library is ready.');

      const card = screen.getByRole('complementary', { name: 'Getting started' });
      expect(within(card).getByRole('link', { name: 'Try search.' })).toHaveAttribute(
        'href',
        '/search',
      );
      expect(within(card).getByRole('link', { name: 'Start an album.' })).toHaveAttribute(
        'href',
        '/?tab=albums',
      );
      expect(within(card).getByRole('link', { name: 'Enable offline downloads.' })).toHaveAttribute(
        'href',
        '/settings',
      );
    });
  });

  describe('Listening History shelf (ticket 17)', () => {
    const playedRow = (overrides: Record<string, unknown> = {}) => ({
      id: 't1',
      title: 'Song A',
      album: 'Album A',
      artist: 'Artist A',
      cover_art: null,
      duration: 180,
      play_count: 7,
      last_played_at: '2026-10-01 10:00:00',
      ...overrides,
    });

    it('renders local plays with counts and asks for exactly one page', async () => {
      mockGetRecentlyPlayed.mockResolvedValue([
        playedRow(),
        playedRow({
          id: 't2',
          title: 'Song B',
          album: null,
          artist: 'Artist B',
          play_count: 1,
        }),
      ]);

      render(HomePage);
      await screen.findByText('Song A');

      expect(screen.getByText('Listening History')).toBeInTheDocument();
      expect(screen.getByText('Song B')).toBeInTheDocument();
      expect(screen.getByText('7 plays')).toBeInTheDocument();
      expect(screen.getByText('1 play')).toBeInTheDocument();
      // Offline-capable local read — one bounded page, no server round trip.
      expect(mockGetRecentlyPlayed).toHaveBeenCalledWith(12);
    });

    it('invites the first play when nothing has been played yet', async () => {
      render(HomePage);
      await screen.findByText(/Nothing played yet/);
      // The shelf's empty copy renders immediately; the local read catches up.
      await waitFor(() => expect(mockGetRecentlyPlayed).toHaveBeenCalledWith(12));
    });

    it('plays a history row with the rest of the history as its queue', async () => {
      mockGetRecentlyPlayed.mockResolvedValue([
        playedRow(),
        playedRow({ id: 't2', title: 'Song B' }),
      ]);
      const user = userEvent.setup();

      render(HomePage);
      await user.click(await screen.findByRole('button', { name: 'Play Song A' }));

      expect(mockPlayTrack).toHaveBeenCalledTimes(1);
      const [track, queue] = mockPlayTrack.mock.calls[0]!;
      expect(track).toMatchObject({ id: 't1', title: 'Song A', artist: 'Artist A' });
      expect(queue).toHaveLength(2);
      expect(queue.map((t: { id: string }) => t.id)).toEqual(['t1', 't2']);
    });

    it('keeps showing the last good history when the local read fails', async () => {
      mockGetRecentlyPlayed.mockRejectedValueOnce(new Error('db busy'));
      render(HomePage);
      // The shelf degrades to its empty copy rather than breaking the page.
      await screen.findByText(/Nothing played yet/);
      expect(screen.getByText('Recently Added')).toBeInTheDocument();
    });
  });

  describe('discovery surfaces (ticket 34)', () => {
    function makeTrack(id: string, title: string) {
      return {
        id,
        title,
        album: 'Album',
        artist: 'Artist',
        track: 1,
        year: 2024,
        genre: 'Rock',
        cover_art: null,
        size: null,
        duration: 180,
        bit_rate: null,
        path: null,
        album_id: 'alb-1',
        artist_id: 'ar-1',
        starred: null,
      };
    }

    function toastMock() {
      return vi.mocked(toast.showToast);
    }

    it('shows a server Top Songs shelf seeded from the newest play', async () => {
      mockGetRecentlyPlayed.mockResolvedValue([
        {
          id: 't1',
          title: 'Song A',
          album: 'Album A',
          artist: 'Boards of Canada',
          cover_art: null,
          duration: 180,
          play_count: 7,
          last_played_at: '2026-10-01 10:00:00',
        },
      ]);
      mockGetTopSongs.mockResolvedValue({
        source: 'server',
        tracks: [makeTrack('top-1', 'Top One'), makeTrack('top-2', 'Top Two')],
      });

      render(HomePage);
      await screen.findByText('Top Songs');

      // Seeded from play history, exactly once, server-labelled.
      expect(mockGetTopSongs).toHaveBeenCalledWith('Boards of Canada', 10);
      expect(screen.getByText('Server')).toBeInTheDocument();
      expect(screen.getByText('Top One')).toBeInTheDocument();
      expect(screen.getByText('Top Two')).toBeInTheDocument();
      expect(screen.getByText(/Most played by Boards of Canada/)).toBeInTheDocument();
    });

    it('hides the Top Songs shelf when the server does not offer it', async () => {
      mockGetTopSongs.mockResolvedValue({ source: 'unsupported', tracks: [] });
      render(HomePage);
      await screen.findByText('Recently Added');
      await waitFor(() => expect(mockGetTopSongs).toHaveBeenCalledTimes(1));

      expect(screen.queryByText('Top Songs')).not.toBeInTheDocument();
      expect(screen.getByText('Recently Added')).toBeInTheDocument();
    });

    it('hides the Top Songs shelf when the command fails — no crash, no fake rows', async () => {
      mockGetTopSongs.mockRejectedValue(new Error('network down'));
      render(HomePage);
      await screen.findByText('Recently Added');
      await waitFor(() => expect(mockGetTopSongs).toHaveBeenCalledTimes(1));

      expect(screen.queryByText('Top Songs')).not.toBeInTheDocument();
      expect(screen.getByText('Recently Added')).toBeInTheDocument();
    });

    it('shows a server Listening Now shelf with a working play action', async () => {
      mockGetNowPlaying.mockResolvedValue({
        source: 'server',
        entries: [
          {
            id: 'np-1',
            title: 'Currently On',
            artist: 'Someone Else',
            album: 'Their Album',
            duration: 200,
            cover_art: null,
            username: 'alice',
            player_name: 'Web',
          },
        ],
      });
      const user = userEvent.setup();

      render(HomePage);
      await screen.findByText('Listening Now');
      expect(screen.getByText('Currently On')).toBeInTheDocument();
      expect(screen.getByText(/alice/)).toBeInTheDocument();

      await user.click(screen.getByRole('button', { name: 'Play Currently On' }));
      await waitFor(() => expect(mockPlayTrack).toHaveBeenCalledTimes(1));
      const [track, queue] = mockPlayTrack.mock.calls[0]!;
      expect(track).toMatchObject({ id: 'np-1', title: 'Currently On' });
      expect(queue).toHaveLength(1);
    });

    it('hides Listening Now when the server does not answer', async () => {
      mockGetNowPlaying.mockResolvedValue({ source: 'unsupported', entries: [] });
      render(HomePage);
      await screen.findByText('Recently Added');
      await waitFor(() => expect(mockGetNowPlaying).toHaveBeenCalledTimes(1));
      expect(screen.queryByText('Listening Now')).not.toBeInTheDocument();
    });

    it('"Shuffle something" plays a server sample and labels it Server', async () => {
      mockGetRandomSongs.mockResolvedValue({
        source: 'server',
        tracks: [makeTrack('rnd-1', 'Random One')],
      });
      const user = userEvent.setup();

      render(HomePage);
      await screen.findByText('Recently Added');
      await user.click(screen.getByRole('button', { name: 'Shuffle something' }));

      await waitFor(() => expect(mockPlayTrack).toHaveBeenCalledTimes(1));
      expect(mockGetRandomSongs).toHaveBeenCalledWith(10);
      expect(toastMock()).toHaveBeenCalledWith(
        expect.objectContaining({ type: 'success', message: expect.stringContaining('Server') }),
      );
    });

    it('labels the local Fisher–Yates fallback "Local shuffle"', async () => {
      mockGetRandomSongs.mockResolvedValue({
        source: 'local',
        tracks: [makeTrack('rnd-2', 'Local One')],
      });
      const user = userEvent.setup();

      render(HomePage);
      await screen.findByText('Recently Added');
      await user.click(screen.getByRole('button', { name: 'Shuffle something' }));

      await waitFor(() => expect(mockPlayTrack).toHaveBeenCalledTimes(1));
      expect(toastMock()).toHaveBeenCalledWith(
        expect.objectContaining({
          message: expect.stringContaining('Local shuffle'),
        }),
      );
      // Never claim server provenance for a local sample.
      const messages = toastMock().mock.calls.map((c) => c[0].message as string);
      expect(messages.at(-1)).not.toContain('\u00b7 Server');
    });

    it('reports a failed shuffle instead of crashing, and re-enables the button', async () => {
      mockGetRandomSongs.mockRejectedValue(new Error('server down'));
      const user = userEvent.setup();

      render(HomePage);
      const button = await screen.findByRole('button', { name: 'Shuffle something' });
      await user.click(button);

      await waitFor(() => expect(toastMock()).toHaveBeenCalled());
      expect(toastMock()).toHaveBeenCalledWith(
        expect.objectContaining({ type: 'error', title: 'Shuffle failed' }),
      );
      expect(mockPlayTrack).not.toHaveBeenCalled();
      await waitFor(() => expect(button).toBeEnabled());
    });
  });
});
