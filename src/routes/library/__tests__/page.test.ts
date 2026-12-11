// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, waitFor } from '@testing-library/svelte';

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('$lib/services/queries', () => ({
  getAllAlbums: vi.fn().mockResolvedValue([]),
  getAllArtists: vi.fn().mockResolvedValue([]),
  getAlbumsByArtist: vi.fn().mockResolvedValue([]),
  getGenres: vi.fn().mockResolvedValue([]),
  getPlaylists: vi.fn().mockResolvedValue([]),
  getPlaylistTracks: vi.fn().mockResolvedValue([]),
  getStarred: vi.fn().mockResolvedValue({ albums: [], artists: [], tracks: [] }),
  getTracksByAlbum: vi.fn().mockResolvedValue([]),
}));
vi.mock('$lib/services/sync', () => ({ runSync: vi.fn() }));
vi.mock('$lib/services/coverart', () => ({ getCoverArtUrl: vi.fn(() => null) }));
vi.mock('$lib/stores/auth.svelte', () => ({
  auth: { serverUrl: 'https://navidrome.example.com', token: 't', salt: 's' },
}));
vi.mock('$lib/stores/player.svelte', () => ({
  player: { queue: [], playTrack: vi.fn() },
}));
vi.mock('$lib/stores/downloads.svelte', () => ({
  downloads: { downloadedTracks: [], init: vi.fn() },
}));
vi.mock('$lib/stores/pinned.svelte', () => ({
  pinned: { items: [], load: vi.fn() },
}));

import LibraryPage from '../+page.svelte';

describe('Library hub page', () => {
  beforeEach(() => vi.clearAllMocks());
  afterEach(() => cleanup());

  it('keeps every core collection and playback destination visible alongside Listen Now', async () => {
    render(LibraryPage);

    await waitFor(() => {
      expect(screen.getByRole('heading', { name: 'Browse Collection' })).toBeInTheDocument();
    });

    expect(screen.getByRole('heading', { name: 'Playback & Offline' })).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Listen Now' })).toHaveAttribute('href', '/');

    for (const [label, href] of [
      [/Albums/, '/?tab=albums'],
      [/Artists/, '/?tab=artists'],
      [/Favorites/, '/?tab=starred'],
      [/Playlists/, '/playlists'],
      [/Genres & Years/, '/genres'],
      [/Folders/, '/folders'],
      [/Queue/, '/queue'],
      [/Downloads/, '/downloads'],
      [/Settings/, '/settings'],
    ] as const) {
      expect(screen.getByRole('link', { name: label })).toHaveAttribute('href', href);
    }
  });
});
