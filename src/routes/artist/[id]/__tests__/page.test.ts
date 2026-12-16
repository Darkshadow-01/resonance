// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, fireEvent, within } from '@testing-library/svelte';

const { mockGetArtist, mockGetAlbumsByArtist, mockGetArtistInfo } = vi.hoisted(() => ({
  mockGetArtist: vi.fn(),
  mockGetAlbumsByArtist: vi.fn(),
  mockGetArtistInfo: vi.fn(),
}));

vi.mock('$app/stores', () => ({
  page: {
    subscribe(run: (value: unknown) => void) {
      run({ url: new URL('http://localhost/artist/ar-1'), params: { id: 'ar-1' } });
      return () => {};
    },
  },
}));

vi.mock('$lib/services/queries', () => ({
  getArtist: mockGetArtist,
  getAlbumsByArtist: mockGetAlbumsByArtist,
  getArtistInfo: mockGetArtistInfo,
}));

vi.mock('$lib/stores/auth.svelte', () => ({
  auth: { serverUrl: 'https://navidrome.example.com', token: 't', salt: 's' },
}));
vi.mock('$lib/services/coverart', () => ({ getCoverArtUrl: vi.fn(() => null) }));
vi.mock('$lib/services/download', () => ({ downloadAlbumTracks: vi.fn().mockResolvedValue([]) }));
vi.mock('$lib/stores/toast.svelte', () => ({ toast: { showToast: vi.fn() } }));
vi.mock('$lib/stores/downloads.svelte', () => ({ downloads: { downloadedTracks: [] } }));
vi.mock('$lib/services/star', () => ({
  starEntity: vi.fn(),
  unstarEntity: vi.fn(),
  refreshStarred: vi.fn(),
}));
vi.mock('$lib/services/star-queue', () => ({ enqueueStar: vi.fn() }));
vi.mock('$lib/stores/player.svelte', () => ({
  get player() {
    return { currentTrack: null, isPlaying: false, playTrack: vi.fn(), togglePlay: vi.fn() };
  },
}));

import ArtistPage from '../+page.svelte';

const artist = {
  id: 'ar-1',
  name: 'John Coltrane',
  album_count: 2,
  cover_art: null,
  starred: null,
};

const albums = [
  {
    id: 'alb-1',
    name: 'Blue Train',
    artist: 'John Coltrane',
    artist_id: 'ar-1',
    song_count: 6,
    duration: 2400,
    created: '2024-01-01',
    cover_art: null,
    year: 1957,
    genre: 'Jazz',
    starred: null,
  },
];

/** Replace window.history with a controllable stub (jsdom's length is fixed). */
function stubHistory(length: number) {
  const back = vi.fn();
  Object.defineProperty(window, 'history', {
    value: { length, back },
    configurable: true,
    writable: true,
  });
  return back;
}

describe('Artist page', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockGetArtist.mockResolvedValue(artist);
    mockGetAlbumsByArtist.mockResolvedValue(albums);
    mockGetArtistInfo.mockRejectedValue(new Error('no info endpoint'));
    stubHistory(1);
  });

  afterEach(() => {
    cleanup();
  });

  it('renders the artist hero and albums once loaded', async () => {
    render(ArtistPage);

    expect(await screen.findByRole('heading', { name: 'John Coltrane' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Albums' })).toBeInTheDocument();
    expect((await screen.findAllByText('Blue Train')).length).toBeGreaterThanOrEqual(1);
    expect(screen.getByText('2 albums')).toBeInTheDocument();
  });

  it('Back prefers history.back() when there is a previous entry (sub-item B)', async () => {
    const back = stubHistory(3);
    render(ArtistPage);
    await screen.findByRole('heading', { name: 'John Coltrane' });

    const link = screen.getByRole('link', { name: /Back/ });
    expect(link).toHaveAttribute('href', '/');

    const notCancelled = await fireEvent.click(link);

    expect(back).toHaveBeenCalledTimes(1);
    // Default navigation was suppressed — history handled it.
    expect(notCancelled).toBe(false);
  });

  it('Back keeps the / href fallback when the history stack has no entry (sub-item B)', async () => {
    const back = stubHistory(1);
    render(ArtistPage);
    await screen.findByRole('heading', { name: 'John Coltrane' });

    const link = screen.getByRole('link', { name: /Back/ });
    const notCancelled = await fireEvent.click(link);

    expect(back).not.toHaveBeenCalled();
    // Default not cancelled: the anchor navigates to its stable href.
    expect(notCancelled).toBe(true);
    expect(link).toHaveAttribute('href', '/');
  });

  it('shows the not-found empty state when the artist lookup fails', async () => {
    mockGetArtist.mockRejectedValue(new Error('gone'));
    render(ArtistPage);

    expect(await screen.findByText('Artist not found')).toBeInTheDocument();
    expect(screen.queryByRole('heading', { name: 'John Coltrane' })).not.toBeInTheDocument();
  });

  it('not-found empty state offers a Browse library link into the artists tab (sub-item A)', async () => {
    mockGetArtist.mockRejectedValue(new Error('gone'));
    render(ArtistPage);

    const notFound = await screen.findByText('Artist not found');
    const status = notFound.closest('[role="status"]')!;
    expect(status).not.toBeNull();

    const link = within(status).getByRole('link', { name: 'Browse library' });
    expect(link).toHaveAttribute('href', '/?tab=artists');
  });

  it('artist with no albums deliberately renders no CTA controls (sub-item A)', async () => {
    mockGetAlbumsByArtist.mockResolvedValue([]);
    render(ArtistPage);

    const empty = await screen.findByText('No albums found');
    const status = empty.closest('[role="status"]')!;
    expect(status).not.toBeNull();
    // Deliberate skip: the page keeps its header, hero, bio and back control —
    // a section-level empty state here would only duplicate those affordances.
    expect(within(status).queryByRole('button')).not.toBeInTheDocument();
    expect(within(status).queryByRole('link')).not.toBeInTheDocument();
  });
});
