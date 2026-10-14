// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, fireEvent, within, waitFor } from '@testing-library/svelte';

const {
  mockGetAlbumById,
  mockGetTracksByAlbum,
  mockGetAlbumFallback,
  mockPlayTrack,
  mockPlayMoreLikeThis,
  mockSetRating,
} = vi.hoisted(() => ({
  mockGetAlbumById: vi.fn(),
  mockGetTracksByAlbum: vi.fn(),
  mockGetAlbumFallback: vi.fn(),
  mockPlayTrack: vi.fn(),
  mockPlayMoreLikeThis: vi.fn().mockResolvedValue(undefined),
  mockSetRating: vi.fn().mockResolvedValue({ source: 'server', rating: 4 }),
}));

vi.mock('$app/stores', () => ({
  page: {
    subscribe(run: (value: unknown) => void) {
      run({ url: new URL('http://localhost/album/alb-1'), params: { id: 'alb-1' } });
      return () => {};
    },
  },
}));

vi.mock('$lib/services/queries', () => ({
  getAlbumById: mockGetAlbumById,
  getTracksByAlbum: mockGetTracksByAlbum,
  getAlbumFallback: mockGetAlbumFallback,
  getPlaylists: vi.fn().mockResolvedValue([]),
}));

vi.mock('$lib/stores/player.svelte', () => ({
  get player() {
    return {
      currentTrack: null,
      isPlaying: false,
      playTrack: mockPlayTrack,
      togglePlay: vi.fn(),
    };
  },
}));

vi.mock('$lib/stores/auth.svelte', () => ({
  // RatingStars refuses to write without a signed-in server.
  auth: {
    serverUrl: 'https://navidrome.example.com',
    token: 't',
    salt: 's',
    isAuthenticated: true,
  },
}));
vi.mock('$lib/services/rating', () => ({
  setRating: (...args: unknown[]) => mockSetRating(...args),
  enqueueRating: vi.fn().mockResolvedValue(undefined),
}));
vi.mock('$lib/services/coverart', () => ({ getCoverArtUrl: vi.fn(() => null) }));
vi.mock('$lib/services/download', () => ({ downloadAlbumTracks: vi.fn().mockResolvedValue([]) }));
vi.mock('$lib/stores/toast.svelte', () => ({ toast: { showToast: vi.fn() } }));
vi.mock('$lib/stores/downloads.svelte', () => ({ downloads: { downloadedTracks: [] } }));
vi.mock('$lib/services/playlists', () => ({ addTrackToPlaylist: vi.fn() }));
vi.mock('$lib/services/star', () => ({
  starEntity: vi.fn(),
  unstarEntity: vi.fn(),
  refreshStarred: vi.fn(),
}));
vi.mock('$lib/services/star-queue', () => ({ enqueueStar: vi.fn() }));
vi.mock('$lib/services/more_like_this', () => ({
  playMoreLikeThis: (...args: unknown[]) => mockPlayMoreLikeThis(...args),
}));

import AlbumPage from '../+page.svelte';

const album = {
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
};

function makeTrack(i: number) {
  return {
    id: `t${i}`,
    title: `Song ${i}`,
    album: 'Blue Train',
    artist: 'John Coltrane',
    track: i,
    year: 1957,
    genre: 'Jazz',
    cover_art: null,
    size: 1024,
    duration: 180,
    bit_rate: 320,
    path: null,
    album_id: 'alb-1',
    artist_id: 'ar-1',
    starred: null,
  };
}

const tracks = [1, 2, 3, 4, 5, 6].map(makeTrack);

/** Play affordances of the track rows, in DOM order (excludes the hero Play album). */
function rowPlayLabels(container: HTMLElement): string[] {
  const expected = tracks.map((t) => `Play ${t.title}`);
  // TrackRow renders one real <button> per row whose accessible name carries
  // the full identification ("Play <title>, <artist>, <album>, <len>"), so
  // match on the title prefix rather than the whole string.
  return [...container.querySelectorAll('button[aria-label]')]
    .map((b) => b.getAttribute('aria-label')!)
    .filter((label) => expected.some((name) => label.startsWith(`${name},`)));
}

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

describe('Album page', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockGetAlbumById.mockResolvedValue(album);
    mockGetTracksByAlbum.mockResolvedValue(tracks);
    mockGetAlbumFallback.mockRejectedValue(new Error('not needed'));
    mockSetRating.mockResolvedValue({ source: 'server', rating: 4 });
    stubHistory(1);
  });

  afterEach(() => {
    cleanup();
  });

  it('renders album title, artist and all tracks', async () => {
    render(AlbumPage);

    expect(await screen.findByRole('heading', { name: 'Blue Train' })).toBeInTheDocument();
    // The artist appears in the hero and on every track row.
    expect(screen.getAllByText('John Coltrane').length).toBeGreaterThanOrEqual(1);
    expect(screen.getByText('Song 1')).toBeInTheDocument();
    expect(screen.getByText('Song 6')).toBeInTheDocument();
  });

  it('windows a 1000-track album — only a slice of rows reaches the DOM (ticket 30)', async () => {
    mockGetTracksByAlbum.mockResolvedValue(
      Array.from({ length: 1000 }, (_, i) => makeTrack(i + 1)),
    );
    const { container } = render(AlbumPage);
    await screen.findByRole('heading', { name: 'Blue Train' });

    const rows = container.querySelectorAll('[data-vl-index]');
    expect(rows.length).toBeGreaterThan(0);
    expect(rows.length).toBeLessThan(60);
    // The window never lies about the list it stands in for.
    expect(rows[0]).toHaveAttribute('aria-setsize', '1000');
    expect(screen.getByText('Song 1')).toBeInTheDocument();
  });

  it('Shuffle play queues a permutation of the tracks without touching the list (sub-item D)', async () => {
    const { container } = render(AlbumPage);
    await screen.findByRole('heading', { name: 'Blue Train' });

    const before = rowPlayLabels(container);
    expect(before).toHaveLength(6);

    await fireEvent.click(screen.getByRole('button', { name: 'Shuffle play album' }));

    expect(mockPlayTrack).toHaveBeenCalledTimes(1);
    const [first, queue] = mockPlayTrack.mock.calls[0] as [unknown, typeof tracks];

    // A permutation: same six tracks, nothing added or dropped.
    expect(queue).toHaveLength(6);
    expect([...queue].map((t) => t.id).sort()).toEqual(tracks.map((t) => t.id).sort());
    // The queued first track leads the queue it was handed.
    expect(first).toBe(queue[0]);

    // The rendered list keeps its original order — the source array is not shuffled in place.
    expect(rowPlayLabels(container)).toEqual(before);
  });

  it('"More like this" seeds from the album\'s first track (ticket 34)', async () => {
    render(AlbumPage);
    await screen.findByRole('heading', { name: 'Blue Train' });

    await fireEvent.click(
      screen.getByRole('button', { name: 'Play tracks similar to this album' }),
    );

    // Similar-tracks commands are track-scoped: the album seeds from track 1.
    expect(mockPlayMoreLikeThis).toHaveBeenCalledTimes(1);
    expect(mockPlayMoreLikeThis).toHaveBeenCalledWith('t1');
  });

  it('Play album queues the tracks in order (unshuffled path still intact)', async () => {
    render(AlbumPage);
    await screen.findByRole('heading', { name: 'Blue Train' });

    await fireEvent.click(screen.getByRole('button', { name: 'Play album' }));

    expect(mockPlayTrack).toHaveBeenCalledTimes(1);
    const [first, queue] = mockPlayTrack.mock.calls[0] as [unknown, typeof tracks];
    // $state proxies the objects, so identity differs from the raw fixture; compare by id.
    expect(first).toMatchObject({ id: tracks[0].id });
    expect(queue).toEqual(tracks);
  });

  it('Back prefers history.back() when there is a previous entry (sub-item B)', async () => {
    const back = stubHistory(3);
    render(AlbumPage);
    await screen.findByRole('heading', { name: 'Blue Train' });

    const link = screen.getByRole('link', { name: /Back/ });
    expect(link).toHaveAttribute('href', '/');

    const notCancelled = await fireEvent.click(link);

    expect(back).toHaveBeenCalledTimes(1);
    // Default navigation was suppressed — history handled it.
    expect(notCancelled).toBe(false);
  });

  it('not-found empty state offers a Browse library link into the albums tab (sub-item A)', async () => {
    // Local lookup misses and the server fallback is unavailable → not found.
    mockGetAlbumById.mockResolvedValue(null);
    render(AlbumPage);

    const notFound = await screen.findByText('Album not found');
    const status = notFound.closest('[role="status"]')!;
    expect(status).not.toBeNull();

    const link = within(status).getByRole('link', { name: 'Browse library' });
    expect(link).toHaveAttribute('href', '/?tab=albums');
  });

  it('Back keeps the / href fallback when the history stack has no entry (sub-item B)', async () => {
    const back = stubHistory(1);
    render(AlbumPage);
    await screen.findByRole('heading', { name: 'Blue Train' });

    const link = screen.getByRole('link', { name: /Back/ });
    const notCancelled = await fireEvent.click(link);

    expect(back).not.toHaveBeenCalled();
    // Default not cancelled: the anchor navigates to its stable href.
    expect(notCancelled).toBe(true);
    expect(link).toHaveAttribute('href', '/');
  });
});

describe('Album rating (ticket 35)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockGetAlbumById.mockResolvedValue(album);
    mockGetTracksByAlbum.mockResolvedValue(tracks);
    mockGetAlbumFallback.mockRejectedValue(new Error('not needed'));
    mockSetRating.mockResolvedValue({ source: 'server', rating: 4 });
    stubHistory(1);
  });

  afterEach(() => {
    cleanup();
  });

  it('puts a five-star strip in the album action row', async () => {
    render(AlbumPage);
    await screen.findByRole('heading', { name: 'Blue Train' });

    const group = screen.getByRole('group', { name: 'Blue Train rating' });
    expect(group).toBeInTheDocument();
    expect(within(group).getAllByRole('button')).toHaveLength(5);
  });

  it('rates the album (entity type album, not track)', async () => {
    render(AlbumPage);
    await screen.findByRole('heading', { name: 'Blue Train' });

    await fireEvent.click(screen.getByRole('button', { name: 'Rate Blue Train 4 stars' }));

    await waitFor(() => expect(mockSetRating).toHaveBeenCalledWith('alb-1', 'album', 4));
  });

  it('keeps the action row wrapping so the star strip never leaves the hero', async () => {
    const { container } = render(AlbumPage);
    await screen.findByRole('heading', { name: 'Blue Train' });

    const group = screen.getByRole('group', { name: 'Blue Train rating' });
    const row = group.parentElement as HTMLElement;
    expect(row).not.toBeNull();
    expect(row.className).toContain('flex-wrap');
    // Sanity: the row really is the hero action row (it also holds Play).
    expect(within(row).getByRole('button', { name: 'Play album' })).toBeInTheDocument();
    expect(container).toBeTruthy();
  });
});
