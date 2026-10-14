// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, fireEvent, waitFor, within } from '@testing-library/svelte';

const { mockGetSong, mockPlayTrack, mockAddToQueue, mockPlayMoreLikeThis, mockSetRating } =
  vi.hoisted(() => ({
    mockGetSong: vi.fn(),
    mockPlayTrack: vi.fn().mockResolvedValue(undefined),
    mockAddToQueue: vi.fn().mockResolvedValue(undefined),
    mockPlayMoreLikeThis: vi.fn().mockResolvedValue(undefined),
    mockSetRating: vi.fn().mockResolvedValue({ source: 'server', rating: 3 }),
  }));

const TRACK = {
  id: 't1',
  title: 'Test Song',
  album: 'Test Album',
  artist: 'Test Artist',
  track: 4,
  year: 2024,
  genre: 'Rock',
  cover_art: null,
  size: 1024,
  duration: 180,
  bit_rate: 320,
  path: null,
  album_id: 'alb-1',
  artist_id: 'ar-1',
  starred: null,
  rating: 3,
};

vi.mock('$app/stores', () => ({
  page: {
    subscribe(run: (value: unknown) => void) {
      run({ url: new URL('http://localhost/track/t1'), params: { id: 't1' } });
      return () => {};
    },
  },
}));

vi.mock('$lib/services/queries', () => ({
  getSong: mockGetSong,
}));

vi.mock('$lib/stores/player.svelte', () => ({
  get player() {
    return {
      currentTrack: null,
      isPlaying: false,
      playTrack: mockPlayTrack,
      togglePlay: vi.fn(),
      addToQueue: mockAddToQueue,
    };
  },
}));

vi.mock('$lib/stores/auth.svelte', () => ({
  auth: {
    serverUrl: 'https://navidrome.example.com',
    token: 't',
    salt: 's',
    isAuthenticated: true,
  },
}));

vi.mock('$lib/services/coverart', () => ({ getCoverArtUrl: vi.fn(() => null) }));
vi.mock('$lib/stores/toast.svelte', () => ({ toast: { showToast: vi.fn() } }));
vi.mock('$lib/services/more_like_this', () => ({
  playMoreLikeThis: (...args: unknown[]) => mockPlayMoreLikeThis(...args),
}));
vi.mock('$lib/services/star', () => ({
  starEntity: vi.fn(),
  unstarEntity: vi.fn(),
  refreshStarred: vi.fn(),
}));
vi.mock('$lib/services/star-queue', () => ({ enqueueStar: vi.fn() }));
vi.mock('$lib/services/rating', () => ({
  setRating: (...args: unknown[]) => mockSetRating(...args),
  enqueueRating: vi.fn().mockResolvedValue(undefined),
}));

import TrackPage from '../+page.svelte';
import { toast } from '$lib/stores/toast.svelte';

const showToast = vi.mocked(toast.showToast);

beforeEach(() => {
  vi.clearAllMocks();
  mockGetSong.mockResolvedValue(TRACK);
  mockSetRating.mockResolvedValue({ source: 'server', rating: 3 });
});

afterEach(() => {
  cleanup();
  // `navigator.clipboard` is absent in jsdom; drop the stub if we added one.
  Reflect.deleteProperty(navigator as unknown as Record<string, unknown>, 'clipboard');
});

describe('Track route (ticket 38 — /track/:id deep link)', () => {
  it('renders the track identity, duration and its album/artist links', async () => {
    render(TrackPage);
    await screen.findByRole('heading', { name: 'Test Song' });

    // The hero links are the deep link's whole point: they route onward.
    const artistLink = screen.getByRole('link', { name: 'Test Artist' });
    expect(artistLink).toHaveAttribute('href', '/artist/ar-1');
    const albumLink = screen.getByRole('link', { name: 'Test Album' });
    expect(albumLink).toHaveAttribute('href', '/album/alb-1');

    // Duration comes back as `3m` in the meta rail (formatDuration 'long').
    expect(screen.getByText('Duration')).toBeInTheDocument();
    expect(screen.getByText('3m')).toBeInTheDocument();
  });

  it('fetches exactly the one song the route names', async () => {
    render(TrackPage);
    await screen.findByRole('heading', { name: 'Test Song' });
    expect(mockGetSong).toHaveBeenCalledWith('t1');
  });

  it('shows a loading state until the song arrives', () => {
    mockGetSong.mockReturnValue(new Promise(() => {}));
    render(TrackPage);
    expect(screen.getByRole('status')).toBeInTheDocument();
    expect(screen.getByText('Loading track...')).toBeInTheDocument();
  });

  it('plays the song as its own queue', async () => {
    render(TrackPage);
    const play = await screen.findByRole('button', { name: 'Play track' });
    await fireEvent.click(play);

    expect(mockPlayTrack).toHaveBeenCalledWith(expect.objectContaining({ id: 't1' }), [
      expect.objectContaining({ id: 't1' }),
    ]);
  });

  it('offers the five-star control for this song', async () => {
    render(TrackPage);
    const group = await screen.findByRole('group', { name: 'Test Song rating' });
    expect(within(group).getAllByRole('button')).toHaveLength(5);

    await fireEvent.click(within(group).getByRole('button', { name: 'Rate Test Song 5 stars' }));
    await waitFor(() => expect(mockSetRating).toHaveBeenCalledWith('t1', 'track', 5));
  });

  it('copies a shareable link for this song', async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, 'clipboard', {
      value: { writeText },
      configurable: true,
    });

    render(TrackPage);
    await fireEvent.click(await screen.findByRole('button', { name: 'Copy link to this track' }));

    await waitFor(() =>
      expect(writeText).toHaveBeenCalledWith(`${window.location.origin}/track/t1`),
    );
    expect(showToast).toHaveBeenCalledWith(
      expect.objectContaining({ type: 'success', title: 'Link copied' }),
    );
  });

  it('queues the song without starting playback', async () => {
    render(TrackPage);
    await fireEvent.click(await screen.findByRole('button', { name: 'Add track to queue' }));
    expect(mockAddToQueue).toHaveBeenCalledWith(expect.objectContaining({ id: 't1' }));
    expect(mockPlayTrack).not.toHaveBeenCalled();
  });

  it('hands the song to the shared more-like-this helper', async () => {
    render(TrackPage);
    await fireEvent.click(
      await screen.findByRole('button', { name: 'Play tracks similar to this track' }),
    );
    expect(mockPlayMoreLikeThis).toHaveBeenCalledWith('t1');
  });

  it('renders a not-found state when the song cannot be loaded', async () => {
    mockGetSong.mockRejectedValue(new Error('no such song'));
    const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {});

    render(TrackPage);
    // Wait on the copy itself: the loading state carries `role="status"` too,
    // so querying the role first would race it.
    const title = await screen.findByText('Track not found');
    expect(title.closest('[role="status"]')).not.toBeNull();

    // The raw backend error must never reach the UI (redact rule).
    expect(document.body.textContent).not.toContain('no such song');
    expect(errSpy).toHaveBeenCalled();
    errSpy.mockRestore();
  });
});
