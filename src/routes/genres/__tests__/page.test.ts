// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';

const { mockGetGenres, mockGetYears, mockGetAlbumsByYear } = vi.hoisted(() => ({
  mockGetGenres: vi.fn(),
  mockGetYears: vi.fn(),
  mockGetAlbumsByYear: vi.fn().mockResolvedValue([]),
}));

vi.mock('$lib/services/queries', () => ({
  getGenres: mockGetGenres,
  getYears: mockGetYears,
  getAlbumsByYear: mockGetAlbumsByYear,
}));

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
    mockGetAlbumsByYear.mockResolvedValue([]);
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
    expect(mockGetAlbumsByYear).toHaveBeenCalledWith(2024);
  });

  it('discards a stale year response when a newer year was selected', async () => {
    const user = userEvent.setup();
    // 2024 hangs until we release it; 2023 answers immediately
    let release2024!: (albums: unknown[]) => void;
    mockGetAlbumsByYear.mockImplementation((year: number) => {
      if (year === 2024) {
        return new Promise((resolve) => {
          release2024 = resolve;
        });
      }
      return Promise.resolve([]);
    });

    render(GenresPage);
    const y2024 = await screen.findByRole('button', { name: /2024/ });
    const y2023 = screen.getByRole('button', { name: /2023/ });

    await user.click(y2024); // slow request in flight
    await user.click(y2023); // newer selection — must win
    await screen.findByText(/No albums from 2023/);

    // stale 2024 response lands late and must be dropped
    release2024([{ id: 'a-2024', name: 'From 2024' }]);
    await new Promise((r) => setTimeout(r, 0));

    expect(screen.getByText(/No albums from 2023/)).toBeInTheDocument();
    expect(screen.queryByText(/No albums from 2024/)).not.toBeInTheDocument();
    expect(y2024).toHaveAttribute('aria-pressed', 'false');
    expect(y2023).toHaveAttribute('aria-pressed', 'true');
  });
});
