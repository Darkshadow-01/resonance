// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, fireEvent } from '@testing-library/svelte';

const { mockPlayTrack, mockAddToQueue, mockGetPlaylists, mockAddTrackToPlaylist } = vi.hoisted(
  () => ({
    mockPlayTrack: vi.fn(),
    mockAddToQueue: vi.fn(),
    mockGetPlaylists: vi.fn().mockResolvedValue([]),
    mockAddTrackToPlaylist: vi.fn().mockResolvedValue(undefined),
  }),
);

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
      playTrack: mockPlayTrack,
      addToQueue: mockAddToQueue,
    };
  },
}));

vi.mock('$lib/stores/auth.svelte', () => ({
  auth: {
    serverUrl: 'https://navidrome.example.com',
    token: 'testtoken',
    salt: 'testsalt',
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

vi.mock('$lib/stores/toast.svelte', () => ({
  toast: { showToast: vi.fn() },
}));

import TrackRow from '../TrackRow.svelte';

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
    const row = screen.getByRole('button', { name: 'Play Test Song' });
    await fireEvent.click(row);
    expect(mockPlayTrack).toHaveBeenCalled();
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
});
