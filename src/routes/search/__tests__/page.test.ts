// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, within, waitFor, fireEvent } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';

const {
  mockSearchLibrary,
  mockSearchLocal,
  mockGetPlaylists,
  mockGetRecentSearches,
  mockGetGenres,
  mockGetLibraryDecades,
  mockBrowseLibraryFacets,
} = vi.hoisted(() => ({
  mockSearchLibrary: vi.fn(),
  mockSearchLocal: vi.fn(),
  mockGetPlaylists: vi.fn().mockResolvedValue([]),
  mockGetRecentSearches: vi.fn(() => []),
  mockGetGenres: vi.fn().mockResolvedValue([{ genre: 'Jazz', album_count: 2 }]),
  mockGetLibraryDecades: vi.fn().mockResolvedValue([2020, 1990]),
  mockBrowseLibraryFacets: vi.fn(),
}));

vi.mock('$lib/services/queries', () => ({
  searchLibrary: mockSearchLibrary,
  searchLocal: mockSearchLocal,
  getPlaylists: mockGetPlaylists,
  getGenres: mockGetGenres,
  getLibraryDecades: mockGetLibraryDecades,
  browseLibraryFacets: mockBrowseLibraryFacets,
  getAllAlbums: vi.fn().mockResolvedValue([]),
  getAllArtists: vi.fn().mockResolvedValue([]),
}));
vi.mock('$lib/services/recent-searches', () => ({
  getRecentSearches: mockGetRecentSearches,
  addRecentSearch: vi.fn((q: string) => [q]),
  clearRecentSearches: vi.fn(() => []),
  removeRecentSearch: vi.fn((q: string) => [q]),
}));
vi.mock('$lib/stores/auth.svelte', () => ({
  auth: { serverUrl: 'https://navidrome.example.com', token: 't', salt: 's' },
}));
vi.mock('$lib/services/coverart', () => ({
  getCoverArtUrl: vi.fn(() => null),
  handleImageError: vi.fn(),
}));
vi.mock('$lib/stores/player.svelte', () => ({
  player: {
    currentTrack: null,
    isPlaying: false,
    playTrack: vi.fn(),
    addToQueue: vi.fn(),
    togglePlay: vi.fn(),
  },
}));
vi.mock('$lib/stores/downloads.svelte', () => ({ downloads: { downloadedTracks: [] } }));
vi.mock('$lib/services/playlists', () => ({ addTrackToPlaylist: vi.fn() }));
vi.mock('$lib/stores/toast.svelte', () => ({ toast: { showToast: vi.fn() } }));
vi.mock('$lib/services/star', () => ({
  starEntity: vi.fn(),
  unstarEntity: vi.fn(),
  refreshStarred: vi.fn(),
}));
vi.mock('$lib/services/star-queue', () => ({ enqueueStar: vi.fn() }));

import SearchPage from '../+page.svelte';

function album(overrides: Record<string, unknown> = {}) {
  return {
    id: 'alb-1',
    name: 'Blue Train',
    artist: 'John Coltrane',
    artist_id: 'ar-1',
    song_count: 5,
    duration: 2000,
    created: '2024-01-01',
    cover_art: null,
    year: 1957,
    genre: 'Jazz',
    starred: null,
    ...overrides,
  };
}

const emptyResults = { artists: [], albums: [], tracks: [] };

function artist(overrides: Record<string, unknown> = {}) {
  return {
    id: 'ar-1',
    name: 'John Coltrane',
    album_count: 4,
    cover_art: null,
    starred: null,
    ...overrides,
  };
}

function track(overrides: Record<string, unknown> = {}) {
  return {
    id: 'trk-1',
    title: 'Naima',
    album: 'Giant Steps',
    artist: 'John Coltrane',
    track: 2,
    year: 1960,
    genre: 'Jazz',
    cover_art: null,
    size: null,
    duration: 260,
    bit_rate: null,
    path: null,
    album_id: 'alb-1',
    artist_id: 'ar-1',
    starred: null,
    ...overrides,
  };
}

async function typeQuery(user: ReturnType<typeof userEvent.setup>, term: string) {
  const input = screen.getByRole('searchbox', { name: 'Search library' });
  await user.type(input, term);
}

describe('Search page empty states', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockGetRecentSearches.mockReturnValue([]);
    mockGetPlaylists.mockResolvedValue([]);
  });

  afterEach(() => {
    cleanup();
  });

  it('shows the no-results empty state with Clear search and Browse library CTAs (sub-item A)', async () => {
    mockSearchLibrary.mockResolvedValue({
      results: emptyResults,
      source: 'local',
      remoteFailed: false,
    });
    const user = userEvent.setup();
    render(SearchPage);

    await typeQuery(user, 'zzzzz');

    const noResults = await screen.findByText(/No results for/);
    const status = noResults.closest('[role="status"]')!;
    expect(status).not.toBeNull();

    // Browse library is a real link into the albums tab.
    const browse = within(status).getByRole('link', { name: 'Browse library' });
    expect(browse).toHaveAttribute('href', '/?tab=albums');

    // Clear search resets the query back to the idle empty state.
    // fireEvent rather than userEvent: this button only just mounted (it appears
    // with the results), and userEvent's multi-step click yields to the event
    // loop between pointerdown/mousedown/click, letting Svelte's flush of
    // `isSearching`/`results` swap the node out from under it. A synchronous
    // dispatch removes that race without weakening the assertion.
    await fireEvent.click(within(status).getByRole('button', { name: 'Clear search' }));
    // The controlled input clears on the next flush — assert asynchronously.
    await waitFor(() =>
      expect(screen.getByRole('searchbox', { name: 'Search library' })).toHaveValue(''),
    );
    expect(await screen.findByText('Search your library')).toBeInTheDocument();
    expect(screen.queryByRole('link', { name: 'Browse library' })).not.toBeInTheDocument();
  });

  it('shows Show all results when the active filter excludes everything (sub-item A)', async () => {
    mockSearchLibrary.mockResolvedValue({
      results: { artists: [], albums: [album()], tracks: [] },
      source: 'local',
      remoteFailed: false,
    });
    const user = userEvent.setup();
    render(SearchPage);

    await typeQuery(user, 'coltrane');
    expect(await screen.findByText('Blue Train')).toBeInTheDocument();

    // Filter to a type with zero matches in this result set.
    const pills = screen.getByRole('group', { name: 'Filter results' });
    await user.click(within(pills).getByRole('button', { name: /Artists/ }));

    const filterEmpty = await screen.findByText('No artists in these results');
    const status = filterEmpty.closest('[role="status"]')!;
    expect(status).not.toBeNull();
    expect(screen.queryByText('Blue Train')).not.toBeInTheDocument();

    await user.click(within(status).getByRole('button', { name: 'Show all results' }));

    expect(await screen.findByText('Blue Train')).toBeInTheDocument();
    expect(screen.queryByText('No artists in these results')).not.toBeInTheDocument();
  });

  it('renders the idle empty state when the query is empty, deliberately with no controls', () => {
    render(SearchPage);
    expect(screen.getByText('Search your library')).toBeInTheDocument();

    // Deliberate skip (sub-item A): the way forward here is typing a query,
    // so the idle state must not render a button or link control at all.
    const status = screen.getByRole('status');
    expect(within(status).queryByRole('button')).not.toBeInTheDocument();
    expect(within(status).queryByRole('link')).not.toBeInTheDocument();
  });
});

describe('Search page paging (ticket 16)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockGetRecentSearches.mockReturnValue([]);
    mockGetPlaylists.mockResolvedValue([]);
  });

  afterEach(() => {
    cleanup();
  });

  /** Local results for "naima" with one more track page waiting by default. */
  function localSearch(overrides: Partial<SearchResults> = {}) {
    return {
      results: {
        artists: [],
        albums: [],
        tracks: [track()],
        has_more: { artists: false, albums: false, tracks: true },
        ...overrides,
      },
      source: 'local' as const,
      remoteFailed: false,
    };
  }

  it('appends the next page of a section and hides Load more at has_more false', async () => {
    const user = userEvent.setup();
    mockSearchLibrary.mockResolvedValue(localSearch());
    mockSearchLocal.mockResolvedValue({
      artists: [],
      albums: [],
      tracks: [track({ id: 'trk-2', title: 'Naima (alternate take)' })],
      has_more: { artists: false, albums: false, tracks: false },
    });

    render(SearchPage);
    await typeQuery(user, 'naima');

    const loadMore = await screen.findByRole('button', { name: 'Load more tracks' });
    await user.click(loadMore);

    // Offset is the row count already on screen; limit matches the backend default.
    expect(mockSearchLocal).toHaveBeenCalledWith('naima', {
      section: 'tracks',
      limit: 30,
      offset: 1,
    });
    expect(await screen.findByText('Naima (alternate take)')).toBeInTheDocument();
    // Page one is still there — this appends, never replaces.
    expect(screen.getByText('Naima')).toBeInTheDocument();
    // has_more came back false: the pager retires itself.
    await waitFor(() =>
      expect(screen.queryByRole('button', { name: 'Load more tracks' })).not.toBeInTheDocument(),
    );
  });

  it('keeps the other sections when a section-scoped page returns them empty', async () => {
    const user = userEvent.setup();
    mockSearchLibrary.mockResolvedValue(localSearch({ artists: [artist()], albums: [album()] }));
    // Exactly what the backend sends for section: 'tracks' — the two sections
    // the caller did not ask for come back empty with has_more false.
    mockSearchLocal.mockResolvedValue({
      artists: [],
      albums: [],
      tracks: [track({ id: 'trk-2', title: 'Naima (alternate take)' })],
      has_more: { artists: false, albums: false, tracks: false },
    });

    render(SearchPage);
    await typeQuery(user, 'naima');
    expect(await screen.findByText('Blue Train')).toBeInTheDocument();
    expect(screen.getByText('John Coltrane')).toBeInTheDocument(); // artist row

    await user.click(await screen.findByRole('button', { name: 'Load more tracks' }));

    expect(await screen.findByText('Naima (alternate take)')).toBeInTheDocument();
    // Untouched by the scoped response.
    expect(screen.getByText('Blue Train')).toBeInTheDocument();
    expect(screen.getByText('John Coltrane')).toBeInTheDocument();
    expect(mockSearchLocal).toHaveBeenCalledWith('naima', {
      section: 'tracks',
      limit: 30,
      offset: 1,
    });
  });

  it('shows the year on album and track results', async () => {
    const user = userEvent.setup();
    mockSearchLibrary.mockResolvedValue(
      localSearch({ albums: [album({ year: 1957 })], tracks: [track({ year: 1960 })] }),
    );

    render(SearchPage);
    await typeQuery(user, 'coltrane');

    expect(await screen.findByText('Blue Train')).toBeInTheDocument();
    expect(screen.getByText('John Coltrane · 1957')).toBeInTheDocument();
    expect(screen.getByText('John Coltrane · 1960')).toBeInTheDocument();
  });
});

describe('Search field clear button (replaces the suppressed native cancel)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockSearchLibrary.mockResolvedValue(emptyResults);
    mockSearchLocal.mockResolvedValue(emptyResults);
    mockGetRecentSearches.mockReturnValue([]);
  });

  afterEach(() => cleanup());

  it('swaps the palette chip for Clear query while a query is typed', async () => {
    const user = userEvent.setup();
    render(SearchPage);
    // Idle field advertises the palette…
    expect(screen.getByRole('button', { name: /Open command palette/ })).toBeInTheDocument();

    await typeQuery(user, 'blue');

    // …and yields its slot to the clear button once there is something to
    // clear (the native ::webkit-search-cancel-button is suppressed in
    // app.css with no replacement — this is the replacement).
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Clear query' })).toBeInTheDocument(),
    );
    expect(screen.queryByRole('button', { name: /Open command palette/ })).not.toBeInTheDocument();
  });

  it('clearing empties the field, restores the chip and keeps focus in the input', async () => {
    const user = userEvent.setup();
    render(SearchPage);
    await typeQuery(user, 'blue');

    const clear = await screen.findByRole('button', { name: 'Clear query' });
    await user.click(clear);

    const input = screen.getByRole('searchbox', { name: 'Search library' });
    expect((input as HTMLInputElement).value).toBe('');
    // Focus returns to the field so typing continues without another tap.
    expect(input).toHaveFocus();
    expect(screen.getByRole('button', { name: /Open command palette/ })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Clear query' })).not.toBeInTheDocument();
  });
});

describe('Library-wide facet browsing without a search query (Rank 2)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockGetRecentSearches.mockReturnValue([]);
    mockGetPlaylists.mockResolvedValue([]);
    mockGetGenres.mockResolvedValue([{ genre: 'Jazz', album_count: 2 }]);
    mockGetLibraryDecades.mockResolvedValue([2020, 1990]);
    mockBrowseLibraryFacets.mockResolvedValue({
      artists: [artist()],
      albums: [album()],
      tracks: [track({ path: '/music/naima.flac' })],
      has_more: { artists: false, albums: false, tracks: false },
    });
  });

  afterEach(() => cleanup());

  it('queries browseLibraryFacets when Lossless is toggled with an empty search input', async () => {
    const user = userEvent.setup();
    render(SearchPage);

    const losslessBtn = screen.getByRole('button', { name: 'Lossless' });
    await user.click(losslessBtn);

    await waitFor(() =>
      expect(mockBrowseLibraryFacets).toHaveBeenCalledWith(
        expect.objectContaining({
          query: null,
          losslessOnly: true,
          downloadedOnly: false,
        }),
      ),
    );
    expect(await screen.findByText('Blue Train')).toBeInTheDocument();
    expect(mockSearchLibrary).not.toHaveBeenCalled();

    // Clear filters returns to idle empty state
    await user.click(screen.getByRole('button', { name: 'Clear filters' }));
    expect(await screen.findByText('Search your library')).toBeInTheDocument();
  });

  it('queries browseLibraryFacets when selecting a decade', async () => {
    const user = userEvent.setup();
    render(SearchPage);

    const decadeSelect = await screen.findByLabelText('Filter by decade');
    await waitFor(() => expect(within(decadeSelect).getByText('1990s')).toBeInTheDocument());
    await user.selectOptions(decadeSelect, '1990');

    await waitFor(() =>
      expect(mockBrowseLibraryFacets).toHaveBeenCalledWith(
        expect.objectContaining({
          query: null,
          decade: 1990,
        }),
      ),
    );
  });
});
