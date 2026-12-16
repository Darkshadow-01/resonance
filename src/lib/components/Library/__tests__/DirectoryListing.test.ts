// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, fireEvent, waitFor, within } from '@testing-library/svelte';

const { mockGetMusicDirectory, mockPlayTrack } = vi.hoisted(() => ({
  mockGetMusicDirectory: vi.fn(),
  mockPlayTrack: vi.fn(),
}));

vi.mock('$lib/services/folders', () => ({
  getMusicDirectory: (...args: unknown[]) => mockGetMusicDirectory(...args),
}));

// TrackRow's own dependencies: this test renders the real row so "a song is a
// playable row" is verified against the component that will actually be used.
vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('$lib/services/queries', () => ({ getPlaylists: vi.fn().mockResolvedValue([]) }));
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
  auth: {
    serverUrl: 'https://navidrome.example.com',
    token: 't',
    salt: 's',
    isAuthenticated: true,
  },
}));
vi.mock('$lib/services/rating', () => ({
  setRating: vi.fn().mockResolvedValue({ source: 'server', rating: 4 }),
  enqueueRating: vi.fn().mockResolvedValue(undefined),
}));
vi.mock('$lib/services/coverart', () => ({ getCoverArtUrl: vi.fn(() => null) }));
vi.mock('$lib/services/download', () => ({ downloadTrack: vi.fn(), downloadAlbumTracks: vi.fn() }));
vi.mock('$lib/stores/toast.svelte', () => ({ toast: { showToast: vi.fn() } }));
vi.mock('$lib/stores/downloads.svelte', () => ({ downloads: { downloadedTracks: [] } }));
vi.mock('$lib/services/playlists', () => ({ addTrackToPlaylist: vi.fn() }));
vi.mock('$lib/services/star', () => ({
  starEntity: vi.fn(),
  unstarEntity: vi.fn(),
  refreshStarred: vi.fn(),
}));
vi.mock('$lib/services/star-queue', () => ({ enqueueStar: vi.fn() }));
vi.mock('$lib/services/more_like_this', () => ({ playMoreLikeThis: vi.fn() }));

import DirectoryListing from '../DirectoryListing.svelte';

const song = (id: string, title: string, track: number) => ({
  id,
  title,
  album: 'OK Computer',
  artist: 'Radiohead',
  track,
  year: 1997,
  genre: 'Alternative',
  cover_art: 'al-1',
  size: 4_000_000,
  duration: 284,
  bit_rate: 1000,
  path: `Radiohead/OK Computer/0${track} ${title}.flac`,
  album_id: 'al-1',
  artist_id: 'ar-1',
  starred: null,
});

const folder = (id: string, title: string) => ({
  is_dir: true,
  track: {
    ...song(id, title, 0),
    duration: 0,
    album: null,
    artist: null,
    album_id: null,
    artist_id: null,
    path: null,
    size: null,
    bit_rate: null,
    track: null,
    year: null,
    genre: null,
    cover_art: null,
  },
});

describe('DirectoryListing', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  afterEach(() => {
    cleanup();
  });

  it('renders the server name as the heading and folders as links', async () => {
    mockGetMusicDirectory.mockResolvedValue({
      id: 'ar-1',
      name: 'Radiohead',
      entries: [folder('al-1', 'OK Computer'), { is_dir: false, track: song('tr-1', 'Airbag', 1) }],
    });

    render(DirectoryListing, { props: { directoryId: 'ar-1' } });

    await waitFor(() =>
      expect(screen.getByRole('heading', { level: 1 })).toHaveTextContent('Radiohead'),
    );
    // The name is not derivable from the id, which is why it comes from Rust.
    expect(mockGetMusicDirectory).toHaveBeenCalledWith('ar-1');

    const link = screen.getByRole('link', { name: /OK Computer/ });
    expect(link).toHaveAttribute('href', '/folders/al-1');
    // A folder is navigable, never playable: the row is an anchor and carries no
    // play control of its own, unlike the song row beside it.
    expect(within(link).queryByRole('button')).not.toBeInTheDocument();
    expect(screen.getByText('Airbag')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /^Play Airbag/ })).toBeInTheDocument();
  });

  it('percent-encodes an id that would otherwise break the route', async () => {
    mockGetMusicDirectory.mockResolvedValue({
      id: '',
      name: 'Folders',
      entries: [folder('a/b#c', 'Odd')],
    });

    render(DirectoryListing, { props: { directoryId: null } });

    const link = await screen.findByRole('link', { name: /Odd/ });
    expect(link).toHaveAttribute('href', '/folders/a%2Fb%23c');
  });

  it('plays every song in the folder, in the order the server listed them', async () => {
    mockGetMusicDirectory.mockResolvedValue({
      id: 'al-1',
      name: 'OK Computer',
      entries: [
        { is_dir: false, track: song('tr-2', 'Paranoid Android', 2) },
        { is_dir: false, track: song('tr-1', 'Airbag', 1) },
      ],
    });

    render(DirectoryListing, { props: { directoryId: 'al-1' } });

    const playAll = await screen.findByRole('button', { name: /Play 2/ });
    await fireEvent.click(playAll);

    // Disc/track order is the server's, not editorial: the first row starts
    // playback and the rest queue behind it in the same order.
    expect(mockPlayTrack).toHaveBeenCalledTimes(1);
    const [first, queue] = mockPlayTrack.mock.calls[0];
    expect(first.id).toBe('tr-2');
    expect(queue.map((t: { id: string }) => t.id)).toEqual(['tr-2', 'tr-1']);
  });

  it('hides Play all for a single song (there is nothing to queue)', async () => {
    mockGetMusicDirectory.mockResolvedValue({
      id: 'al-1',
      name: 'Single',
      entries: [{ is_dir: false, track: song('tr-1', 'Airbag', 1) }],
    });

    render(DirectoryListing, { props: { directoryId: 'al-1' } });

    expect(await screen.findByText('Airbag')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /Play \d/ })).not.toBeInTheDocument();
  });

  /**
   * The distinction this surface exists to keep: a folder that failed to load
   * and a folder with no files must not look the same. A tree that renders "no
   * files" when the server was unreachable is a lie about the library.
   */
  it('surfaces a failure as an alert, never as an empty folder', async () => {
    mockGetMusicDirectory.mockRejectedValue(new Error('Network error'));

    render(DirectoryListing, { props: { directoryId: 'al-1' } });

    expect(await screen.findByRole('alert')).toBeInTheDocument();
    expect(screen.queryByText('Nothing in this folder')).not.toBeInTheDocument();
    // The retry re-asks rather than leaving the user stuck on the error.
    await fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(mockGetMusicDirectory).toHaveBeenCalledTimes(2);
  });

  it('shows the empty state when the server really lists nothing', async () => {
    mockGetMusicDirectory.mockResolvedValue({ id: 'al-9', name: 'Empty', entries: [] });

    render(DirectoryListing, { props: { directoryId: 'al-9' } });

    expect(await screen.findByText('Nothing in this folder')).toBeInTheDocument();
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });

  it('re-reads when the id changes (folder → folder navigation reuses the component)', async () => {
    mockGetMusicDirectory.mockResolvedValue({ id: 'a', name: 'First', entries: [] });
    const { rerender } = render(DirectoryListing, { props: { directoryId: 'a' } });
    await waitFor(() => expect(mockGetMusicDirectory).toHaveBeenCalledWith('a'));

    mockGetMusicDirectory.mockResolvedValue({ id: 'b', name: 'Second', entries: [] });
    await rerender({ directoryId: 'b' });

    await waitFor(() =>
      expect(screen.getByRole('heading', { level: 1 })).toHaveTextContent('Second'),
    );
    expect(mockGetMusicDirectory).toHaveBeenLastCalledWith('b');
  });

  it('asks for the root with a null id and shows the root subtitle', async () => {
    mockGetMusicDirectory.mockResolvedValue({
      id: '',
      name: 'Folders',
      entries: [folder('ar-1', 'Radiohead')],
    });

    render(DirectoryListing, { props: { directoryId: null } });

    // The root is asked for with `null`, and the name in the heading is the
    // one Rust supplied — the page does not hardcode "Folders".
    const heading = await screen.findByRole('heading', { level: 1 });
    expect(heading).toHaveTextContent('Folders');
    expect(mockGetMusicDirectory).toHaveBeenCalledWith(null);
    expect(
      screen.getByText(/the library as it is stored, not as it is tagged/),
    ).toBeInTheDocument();
  });
});
