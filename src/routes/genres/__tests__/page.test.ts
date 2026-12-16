// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';

const { mockGetGenres, mockGetYears, mockGetAlbumsByYear, mockRunSync } = vi.hoisted(() => ({
  mockGetGenres: vi.fn(),
  mockGetYears: vi.fn(),
  mockGetAlbumsByYear: vi.fn().mockResolvedValue({ albums: [], has_more: false }),
  mockRunSync: vi.fn().mockResolvedValue(undefined),
}));

vi.mock('$lib/services/queries', async (importOriginal) => ({
  ...(await importOriginal<typeof import('$lib/services/queries')>()),
  getGenres: mockGetGenres,
  getYears: mockGetYears,
  getAlbumsByYear: mockGetAlbumsByYear,
}));
vi.mock('$lib/services/sync', () => ({ runSync: mockRunSync }));

import GenresPage from '../+page.svelte';

describe('Browse page (genres)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockGetGenres.mockResolvedValue([
      { genre: 'Rock', album_count: 42 },
      { genre: 'Jazz', album_count: 7 },
    ]);
    mockGetYears.mockResolvedValue([
      { year: 2024, album_count: 3 },
      { year: 2023, album_count: 9 },
    ]);
    mockGetAlbumsByYear.mockResolvedValue({ albums: [], has_more: false });
  });

  afterEach(() => {
    cleanup();
  });

  it('renders the serif page heading', async () => {
    render(GenresPage);
    const h1 = await screen.findByRole('heading', { name: 'Browse' });
    expect(h1).toBeInTheDocument();
    expect(h1.className).toContain('heading-serif');
  });

  it('empty Browse page offers a Sync library CTA that runs the sync (sub-item A)', async () => {
    const user = userEvent.setup();
    mockGetGenres.mockResolvedValue([]);
    mockGetYears.mockResolvedValue([]);
    // Honor runSync's real contract: success invokes onSuccess (sync.ts).
    mockRunSync.mockImplementation(async (opts: { onSuccess?: () => void | Promise<void> }) => {
      await opts.onSuccess?.();
    });

    render(GenresPage);
    const empty = await screen.findByText('No genres yet');
    const status = empty.closest('[role="status"]')!;
    expect(status).not.toBeNull();

    // No link actions here: sync is the only forward path from this state.
    expect(within(status).queryByRole('link')).not.toBeInTheDocument();

    await user.click(within(status).getByRole('button', { name: 'Sync library' }));

    expect(mockRunSync).toHaveBeenCalledTimes(1);
    // The success path re-reads genres so a fresh sync can populate the page.
    await vi.waitFor(() => expect(mockGetGenres).toHaveBeenCalledTimes(2));
  });

  it('shows the decision-6 scope pill row with mono counts', async () => {
    render(GenresPage);
    await screen.findByRole('group', { name: 'Browse scope' });

    const all = screen.getByRole('button', { name: /All/ });
    expect(all).toHaveAttribute('aria-pressed', 'true');
    // counts: 2 genres + 2 years
    expect(all.textContent).toContain('4');
    expect(screen.getByRole('button', { name: /Genres/ }).textContent).toContain('2');
    expect(screen.getByRole('button', { name: /Years/ }).textContent).toContain('2');
  });

  it('hides the Years section when Genres scope is selected', async () => {
    const user = userEvent.setup();
    render(GenresPage);
    await screen.findByRole('group', { name: 'Browse scope' });
    expect(screen.getByRole('heading', { name: 'Years' })).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: /Genres/ }));

    expect(screen.queryByRole('heading', { name: 'Years' })).not.toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Genres' })).toBeInTheDocument();
  });

  it('hides the Genres section when Years scope is selected', async () => {
    const user = userEvent.setup();
    render(GenresPage);
    await screen.findByRole('group', { name: 'Browse scope' });

    await user.click(screen.getByRole('button', { name: /Years/ }));

    expect(screen.queryByRole('heading', { name: 'Genres' })).not.toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Years' })).toBeInTheDocument();
    expect(screen.queryByRole('link', { name: /Rock/ })).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: /2024/ })).toBeInTheDocument();
  });

  it('renders genre chips with their album counts', async () => {
    render(GenresPage);
    expect(await screen.findByText('Rock')).toBeInTheDocument();
    expect(screen.getByText('Jazz')).toBeInTheDocument();
    expect(screen.getByText('42')).toBeInTheDocument();
  });

  it('encodes genre names safely into the chip href', async () => {
    mockGetGenres.mockResolvedValue([
      { genre: 'Rock', album_count: 42 },
      { genre: 'Rock & Roll / 100%', album_count: 5 },
    ]);
    const { container } = render(GenresPage);
    await screen.findByText('Rock');

    // plain genre round-trips unchanged
    expect(container.querySelector('a[href="/genres/Rock"]')).not.toBeNull();

    // hostile genre: `/`, `&`, `%` must all be percent-encoded so the path
    // can't be split or the `%` left to throw URIError on the way back
    expect(
      container.querySelector('a[href="/genres/Rock%20%26%20Roll%20%2F%20100%25"]'),
    ).not.toBeNull();
  });

  it('selecting a year chip sets aria-pressed and loads that year', async () => {
    const user = userEvent.setup();
    render(GenresPage);
    const chip = await screen.findByRole('button', { name: /2024/ });

    await user.click(chip);

    expect(chip).toHaveAttribute('aria-pressed', 'true');
    // First page only: the request is bounded by PAGE_SIZE, never "all rows".
    expect(mockGetAlbumsByYear).toHaveBeenCalledWith(2024, 60, 0);
  });

  it('discards a stale year response when a newer year was selected', async () => {
    const user = userEvent.setup();
    // 2024 hangs until we release it; 2023 answers immediately
    let release2024!: (page: { albums: unknown[]; has_more: boolean }) => void;
    mockGetAlbumsByYear.mockImplementation((year: number) => {
      if (year === 2024) {
        return new Promise((resolve) => {
          release2024 = resolve;
        });
      }
      return Promise.resolve({ albums: [], has_more: false });
    });

    render(GenresPage);
    const y2024 = await screen.findByRole('button', { name: /2024/ });
    const y2023 = screen.getByRole('button', { name: /2023/ });

    await user.click(y2024); // slow request in flight
    await user.click(y2023); // newer selection — must win
    await screen.findByText(/No albums from 2023/);

    // stale 2024 response lands late and must be dropped
    release2024({ albums: [{ id: 'a-2024', name: 'From 2024' }], has_more: false });
    await new Promise((r) => setTimeout(r, 0));

    expect(screen.getByText(/No albums from 2023/)).toBeInTheDocument();
    expect(screen.queryByText(/No albums from 2024/)).not.toBeInTheDocument();
    expect(y2024).toHaveAttribute('aria-pressed', 'false');
    expect(y2023).toHaveAttribute('aria-pressed', 'true');
  });

  it('appends the next page when Load more albums is pressed', async () => {
    const user = userEvent.setup();
    mockGetAlbumsByYear.mockResolvedValueOnce({
      albums: [{ id: 'a1', name: 'Album One' }],
      has_more: true,
    });
    render(GenresPage);
    const chip = await screen.findByRole('button', { name: /2024/ });
    await user.click(chip);
    expect((await screen.findAllByText('Album One')).length).toBeGreaterThanOrEqual(1);
    expect(mockGetAlbumsByYear).toHaveBeenCalledWith(2024, 60, 0);

    mockGetAlbumsByYear.mockResolvedValueOnce({
      albums: [{ id: 'a2', name: 'Album Two' }],
      has_more: false,
    });
    await user.click(screen.getByRole('button', { name: 'Load more albums' }));

    expect(mockGetAlbumsByYear).toHaveBeenLastCalledWith(2024, 60, 1);
    expect((await screen.findAllByText('Album Two')).length).toBeGreaterThanOrEqual(1);
    // both pages remain visible and the exhausted pager hides itself
    expect(screen.getAllByText('Album One').length).toBeGreaterThanOrEqual(1);
    expect(screen.queryByRole('button', { name: 'Load more albums' })).not.toBeInTheDocument();
  });

  it('requests only the next page for the newly selected year', async () => {
    const user = userEvent.setup();
    mockGetAlbumsByYear.mockResolvedValueOnce({
      albums: [{ id: 'a1', name: 'Album One' }],
      has_more: true,
    });
    render(GenresPage);
    await user.click(await screen.findByRole('button', { name: /2024/ }));
    expect((await screen.findAllByText('Album One')).length).toBeGreaterThanOrEqual(1);

    // switching years resets paging: 2023 starts back at offset 0
    mockGetAlbumsByYear.mockResolvedValueOnce({
      albums: [{ id: 'b1', name: 'Old Album' }],
      has_more: true,
    });
    await user.click(screen.getByRole('button', { name: /2023/ }));

    expect((await screen.findAllByText('Old Album')).length).toBeGreaterThanOrEqual(1);
    expect(mockGetAlbumsByYear).toHaveBeenLastCalledWith(2023, 60, 0);
    expect(screen.getByText('Load more albums')).toBeInTheDocument();
  });
});
