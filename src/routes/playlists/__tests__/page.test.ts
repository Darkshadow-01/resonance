// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';

const {
  mockGetPlaylists,
  mockRunSync,
  mockCreatePlaylist,
  mockGetCoverArtUrl,
  mockQuerySmartFilterTracks,
  mockGetGenres,
} = vi.hoisted(() => ({
  mockGetPlaylists: vi.fn(),
  mockRunSync: vi.fn().mockResolvedValue(undefined),
  mockCreatePlaylist: vi.fn().mockResolvedValue(true),
  mockGetCoverArtUrl: vi.fn(),
  mockQuerySmartFilterTracks: vi.fn().mockResolvedValue([]),
  mockGetGenres: vi.fn().mockResolvedValue([{ genre: 'Ambient', album_count: 1 }]),
}));

vi.mock('$lib/services/queries', async (importOriginal) => ({
  ...(await importOriginal<typeof import('$lib/services/queries')>()),
  getPlaylists: mockGetPlaylists,
  querySmartFilterTracks: mockQuerySmartFilterTracks,
  getGenres: mockGetGenres,
}));
vi.mock('$lib/services/sync', () => ({ runSync: mockRunSync }));
vi.mock('$lib/services/playlists', () => ({ createPlaylist: mockCreatePlaylist }));
vi.mock('$lib/stores/toast.svelte', () => ({ toast: { showToast: vi.fn() } }));
vi.mock('$lib/stores/auth.svelte', () => ({
  auth: { serverUrl: 'https://navidrome.example.com', token: 't', salt: 's' },
}));
vi.mock('$lib/services/coverart', () => ({ getCoverArtUrl: mockGetCoverArtUrl }));

import PlaylistsPage from '../+page.svelte';

function playlist(overrides: Record<string, unknown> = {}) {
  return {
    id: 'p1',
    name: 'Road Trip',
    comment: null,
    owner: 'me',
    song_count: 12,
    duration: 3600,
    created: null,
    cover_art: null,
    ...overrides,
  };
}

describe('Playlists page', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockRunSync.mockResolvedValue(undefined);
    mockCreatePlaylist.mockResolvedValue(true);
    mockGetPlaylists.mockResolvedValue([]);
    mockGetCoverArtUrl.mockImplementation(
      (_auth: unknown, id: string, size: string) => `http://localhost/cover/${id}_${size}.jpg`,
    );
  });

  afterEach(() => {
    cleanup();
  });

  it('empty state CTAs: Create playlist opens the create form (sub-item A)', async () => {
    const user = userEvent.setup();
    render(PlaylistsPage);

    await screen.findByText('No playlists found');
    expect(screen.queryByLabelText('New playlist name')).not.toBeInTheDocument();

    const status = screen.getByRole('status');
    await user.click(within(status).getByRole('button', { name: 'Create playlist' }));

    expect(screen.getByLabelText('New playlist name')).toBeInTheDocument();
  });

  it('empty state CTAs: Sync runs the sync (sub-item A)', async () => {
    const user = userEvent.setup();
    render(PlaylistsPage);

    await screen.findByText('No playlists found');
    const status = screen.getByRole('status');
    await user.click(within(status).getByRole('button', { name: 'Sync' }));

    expect(mockRunSync).toHaveBeenCalledTimes(1);
  });

  it('renders cover artwork via Artwork inside an aria-hidden container (sub-item C)', async () => {
    mockGetPlaylists.mockResolvedValue([playlist({ id: 'p1', cover_art: 'ca-1' })]);

    const { container } = render(PlaylistsPage);
    await screen.findAllByText('Road Trip');

    expect(mockGetCoverArtUrl).toHaveBeenCalled();
    const img = container.querySelector('img') as HTMLImageElement | null;
    expect(img).not.toBeNull();
    expect(img!.getAttribute('src')).toBe('http://localhost/cover/ca-1_300.jpg');
    expect(img!.closest('[aria-hidden="true"]')).not.toBeNull();
  });

  it('falls back to the ListMusic icon when the playlist has no cover (sub-item C)', async () => {
    mockGetPlaylists.mockResolvedValue([playlist({ id: 'p2', cover_art: null })]);

    const { container } = render(PlaylistsPage);
    const titles = await screen.findAllByText('Road Trip');

    const row = titles[0]!.closest('a')!;
    expect(row.querySelector('img')).toBeNull();
    const coverBox = row.querySelector('[aria-hidden="true"]');
    expect(coverBox).not.toBeNull();
    expect(coverBox!.querySelector('svg')).not.toBeNull();
    expect(container).toBeTruthy();
  });

  it('lists playlists with track count and duration', async () => {
    mockGetPlaylists.mockResolvedValue([
      playlist({ id: 'p3', name: 'Focus', song_count: 5, duration: 600 }),
    ]);

    render(PlaylistsPage);

    expect((await screen.findAllByText('Focus')).length).toBeGreaterThanOrEqual(1);
    expect(screen.getByText('5 tracks')).toBeInTheDocument();
  });

  it('pins the meta-line flex contract: only the comment may shrink (no orphan wraps)', async () => {
    mockGetPlaylists.mockResolvedValue([
      playlist({
        id: 'p4',
        name: 'Road Trip',
        song_count: 3,
        duration: 900,
        comment: 'Windows down.',
      }),
    ]);

    const { container } = render(PlaylistsPage);
    await screen.findAllByText('Road Trip');

    // jsdom applies no layout, so the classes are the contract (Playwright at
    // 390×844 measured the fix: count 62×18 at an 18px line-height = one line).
    // The comment's `truncate` keeps min-width:auto at its full text width as
    // a flex item — it outbid the count span for space and the count collapsed
    // to min-content, rendering "3" and "tracks" on separate lines, until every
    // fixed fragment was `shrink-0` and the comment got `min-w-0`.
    const meta = [...container.querySelectorAll('.meta')].find((m) =>
      (m.textContent ?? '').includes('tracks'),
    )!;
    expect(meta).toBeTruthy();
    const spans = [...meta.querySelectorAll('span')];

    const count = spans.find((s) => (s.textContent ?? '').trim() === '3 tracks')!;
    expect(count.className).toContain('shrink-0');
    expect(count.className).toContain('whitespace-nowrap');

    const comment = spans.find((s) => s.className.includes('truncate'))!;
    expect(comment.className).toContain('min-w-0'); // let truncate do its job
    expect(comment.className).not.toContain('shrink-0'); // the one that gives

    const duration = spans.find((s) => (s.textContent ?? '').includes('15m'))!;
    expect(duration.className).toContain('shrink-0');
    expect(duration.className).toContain('whitespace-nowrap');

    for (const sep of spans.filter((s) => (s.textContent ?? '').trim() === '·')) {
      expect(sep.className).toContain('shrink-0');
    }
  });
});

describe('Smart playlist badge (ticket 36)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockGetPlaylists.mockResolvedValue([]);
    mockGetCoverArtUrl.mockImplementation(
      (_auth: unknown, id: string, size: string) => `http://localhost/cover/${id}_${size}.jpg`,
    );
  });

  afterEach(() => {
    cleanup();
  });

  it('marks a server-derived playlist so the read-only detail page is no surprise', async () => {
    mockGetPlaylists.mockResolvedValue([playlist({ id: 'p1', name: 'Five Stars', smart: true })]);

    render(PlaylistsPage);
    const row = (await screen.findAllByText('Five Stars'))[0]!.closest('a') as HTMLElement;
    const chip = within(row).getByText('Smart');
    expect(chip).toBeInTheDocument();
    // The hint spells the guarantee out on hover; the word is what SRs hear.
    expect(chip).toHaveAttribute('title', expect.stringMatching(/read-only/i));
  });

  it('shows no chip for an ordinary playlist (and none at all when `smart` is absent)', async () => {
    mockGetPlaylists.mockResolvedValue([playlist({ id: 'p1', name: 'Road Trip' })]);

    render(PlaylistsPage);
    const row = (await screen.findAllByText('Road Trip'))[0]!.closest('a') as HTMLElement;
    expect(within(row).queryByText('Smart')).toBeNull();
  });

  it('evaluates Smart Filter drafts in SQL including Lossless only', async () => {
    const user = userEvent.setup();
    mockGetPlaylists.mockResolvedValue([]);
    mockQuerySmartFilterTracks.mockResolvedValue([{ id: 't1' }, { id: 't2' }]);

    render(PlaylistsPage);
    await screen.findByText('No playlists found');

    await user.click(screen.getByRole('button', { name: 'Smart Filter' }));
    const losslessCheckbox = await screen.findByLabelText('Lossless only');
    await user.click(losslessCheckbox);

    await screen.findByText('2 matches');
    expect(mockQuerySmartFilterTracks).toHaveBeenCalledWith(
      expect.objectContaining({ losslessOnly: true }),
    );
  });
});
