// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';

const { mockGetAlbumsByGenre, mockRunSync } = vi.hoisted(() => ({
  mockGetAlbumsByGenre: vi.fn(),
  mockRunSync: vi.fn().mockResolvedValue(undefined),
}));

vi.mock('$app/stores', () => ({
  page: {
    subscribe(run: (value: unknown) => void) {
      run({ url: new URL('http://localhost/genres/Rock'), params: { name: 'Rock' } });
      return () => {};
    },
  },
}));
vi.mock('$lib/services/queries', async (importOriginal) => ({
  ...(await importOriginal<typeof import('$lib/services/queries')>()),
  getAlbumsByGenre: mockGetAlbumsByGenre,
}));
vi.mock('$lib/services/sync', () => ({ runSync: mockRunSync }));

import GenrePage from '../+page.svelte';

describe('Genre detail page empty states (sub-item A)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockGetAlbumsByGenre.mockResolvedValue({ albums: [], has_more: false });
    mockRunSync.mockResolvedValue(undefined);
  });

  afterEach(() => {
    cleanup();
  });

  it('empty genre offers a Sync library CTA that runs the sync (sub-item A)', async () => {
    const user = userEvent.setup();
    // Honor runSync's real contract: success invokes onSuccess (sync.ts).
    mockRunSync.mockImplementation(async (opts: { onSuccess?: () => void | Promise<void> }) => {
      await opts.onSuccess?.();
    });

    render(GenrePage);
    const empty = await screen.findByText('No albums in this genre');
    const status = empty.closest('[role="status"]')!;
    expect(status).not.toBeNull();

    await user.click(within(status).getByRole('button', { name: 'Sync library' }));

    expect(mockRunSync).toHaveBeenCalledTimes(1);
    // Success re-reads the genre's albums so a fresh sync can populate it.
    await vi.waitFor(() => expect(mockGetAlbumsByGenre).toHaveBeenCalledTimes(2));
  });

  it('keeps the visible Browse back link as the way to try another genre', async () => {
    render(GenrePage);
    await screen.findByText('No albums in this genre');

    // "Try another genre" from the description is served by the existing
    // top-of-page link — the empty state itself only needs the sync action.
    const back = screen.getByRole('link', { name: /Browse/ });
    expect(back).toHaveAttribute('href', '/genres');
  });

  it('fetches a bounded first page and appends the next one on Load more', async () => {
    const user = userEvent.setup();
    mockGetAlbumsByGenre.mockResolvedValueOnce({
      albums: [{ id: 'a1', name: 'Album One' }],
      has_more: true,
    });
    render(GenrePage);
    expect((await screen.findAllByText('Album One')).length).toBeGreaterThanOrEqual(1);
    // bounded page request, never "all albums in the genre"
    expect(mockGetAlbumsByGenre).toHaveBeenCalledWith('Rock', 60, 0);

    mockGetAlbumsByGenre.mockResolvedValueOnce({
      albums: [{ id: 'a2', name: 'Album Two' }],
      has_more: false,
    });
    await user.click(screen.getByRole('button', { name: 'Load more albums' }));

    expect(mockGetAlbumsByGenre).toHaveBeenLastCalledWith('Rock', 60, 1);
    expect((await screen.findAllByText('Album Two')).length).toBeGreaterThanOrEqual(1);
    expect(screen.getAllByText('Album One').length).toBeGreaterThanOrEqual(1);
    // exhausted pager hides itself
    expect(screen.queryByRole('button', { name: 'Load more albums' })).not.toBeInTheDocument();
  });
});
