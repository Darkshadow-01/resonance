// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, within } from '@testing-library/svelte';

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('$lib/stores/auth.svelte', () => ({
  auth: { serverUrl: 'https://navidrome.example.com', token: 't', salt: 's' },
}));
vi.mock('$lib/stores/player.svelte', () => ({
  player: { queue: [], playTrack: vi.fn() },
}));
vi.mock('$lib/stores/downloads.svelte', () => ({
  downloads: { downloadedTracks: [], init: vi.fn().mockResolvedValue(undefined) },
}));
vi.mock('$lib/stores/pinned.svelte', () => ({
  pinned: { items: [], load: vi.fn().mockResolvedValue(undefined) },
}));
vi.mock('$lib/services/coverart', () => ({ getCoverArtUrl: vi.fn(() => null) }));
vi.mock('$lib/services/sync', () => ({ runSync: vi.fn().mockResolvedValue(undefined) }));
vi.mock('$lib/services/queries', () => ({
  getAllAlbums: vi.fn().mockResolvedValue([{ id: 'al-1' }, { id: 'al-2' }]),
  getAllArtists: vi.fn().mockResolvedValue([{ id: 'ar-1' }]),
  getPlaylists: vi.fn().mockResolvedValue([]),
  getGenres: vi.fn().mockResolvedValue([{ name: 'Jazz' }]),
  getStarred: vi.fn().mockResolvedValue({ albums: [], artists: [], tracks: [{ id: 'tr-1' }] }),
  getTracksByAlbum: vi.fn().mockResolvedValue([]),
  getPlaylistTracks: vi.fn().mockResolvedValue([]),
  getAlbumsByArtist: vi.fn().mockResolvedValue([]),
}));

import LibraryPage from '../+page.svelte';

describe('Library hub page (/library)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  afterEach(() => cleanup());

  it('connects Home (?tab=) views with all collection and tool destinations without hiding any', async () => {
    render(LibraryPage);

    const region = await screen.findByRole('region', { name: 'Library destinations' });
    await within(region).findByRole('link', { name: /Listen Now/ });

    const expectedHrefs = [
      '/',
      '/?tab=albums',
      '/?tab=artists',
      '/?tab=starred',
      '/playlists',
      '/genres',
      '/folders',
      '/downloads',
      '/queue',
      '/settings',
    ];
    for (const href of expectedHrefs) {
      expect(region.querySelector(`a[href="${href}"]`)).not.toBeNull();
    }

    expect(within(region).getByText(/1 favorite · Home tab/)).toBeInTheDocument();
  });
});
