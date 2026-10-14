// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';

const {
  mockPlayLocalFile,
  mockInit,
  mockDestroy,
  mockDeleteDownload,
  mockClearCache,
  mockSetSort,
  mockDismissActive,
} = vi.hoisted(() => ({
  mockPlayLocalFile: vi.fn().mockResolvedValue(undefined),
  mockInit: vi.fn().mockResolvedValue(undefined),
  mockDestroy: vi.fn(),
  mockDeleteDownload: vi.fn().mockResolvedValue(undefined),
  mockClearCache: vi.fn().mockResolvedValue(undefined),
  mockSetSort: vi.fn().mockResolvedValue(undefined),
  mockDismissActive: vi.fn(),
}));

vi.mock('$lib/stores/player.svelte', () => ({
  player: {
    playLocalFile: mockPlayLocalFile,
  },
}));

vi.mock('$lib/utils/format', () => ({
  formatBytes: vi.fn((n: number) => {
    if (n >= 1048576) return `${(n / 1048576).toFixed(1)} MB`;
    if (n >= 1024) return `${(n / 1024).toFixed(1)} KB`;
    return `${n} B`;
  }),
}));

let downloadedTracks: {
  track_id: string;
  title: string;
  artist: string;
  album: string;
  file_path: string;
  duration: number;
}[] = [];
let activeDownloads: { trackId: string; bytesDownloaded: number; totalBytes: number }[] = [];
let storageUsage: { track_count: number; cache_size_bytes: number } | null = null;

vi.mock('$lib/stores/downloads.svelte', () => ({
  get downloads() {
    return {
      get downloadedTracks() {
        return downloadedTracks;
      },
      get activeDownloads() {
        return activeDownloads;
      },
      get storageUsage() {
        return storageUsage;
      },
      get sortChoice() {
        return { key: 'downloaded', dir: 'desc' as const };
      },
      init: mockInit,
      // The root layout owns the global progress listener teardown (ticket 15);
      // the page must not tear it down, so destroy is asserted NOT to be here.
      destroy: mockDestroy,
      setSort: mockSetSort,
      dismissActive: mockDismissActive,
      deleteDownload: mockDeleteDownload,
      clearCache: mockClearCache,
    };
  },
}));

import DownloadsPage from '../+page.svelte';

describe('Downloads page', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    downloadedTracks = [];
    activeDownloads = [];
    storageUsage = null;
  });

  afterEach(() => {
    cleanup();
  });

  it('renders the page heading and subtitle', () => {
    render(DownloadsPage);
    expect(screen.getByRole('heading', { name: 'Downloads' })).toBeInTheDocument();
    expect(screen.getByText('Offline music library')).toBeInTheDocument();
  });

  it('shows empty state when no downloaded tracks', () => {
    render(DownloadsPage);
    expect(screen.getByText('No downloads yet')).toBeInTheDocument();
    expect(screen.getByText('Download albums or playlists to listen offline.')).toBeInTheDocument();
  });

  it('empty state offers a Browse library CTA into the albums tab (sub-item A)', () => {
    render(DownloadsPage);
    const cta = screen.getByRole('link', { name: 'Browse library' });
    expect(cta).toHaveAttribute('href', '/?tab=albums');
  });

  it('shows downloaded tracks with title and artist', () => {
    downloadedTracks = [
      {
        track_id: 't1',
        title: 'Midnight City',
        artist: 'M83',
        album: 'Hurry Up',
        file_path: '/files/t1.mp3',
        duration: 240,
      },
      {
        track_id: 't2',
        title: 'Blue Monday',
        artist: 'New Order',
        album: 'Power',
        file_path: '/files/t2.mp3',
        duration: 300,
      },
    ];

    render(DownloadsPage);

    expect(screen.getByText('Midnight City')).toBeInTheDocument();
    expect(screen.getByText('M83 · Hurry Up')).toBeInTheDocument();
    expect(screen.getByText('Blue Monday')).toBeInTheDocument();
    expect(screen.getByText('New Order · Power')).toBeInTheDocument();
    expect(screen.queryByText('No downloads yet')).not.toBeInTheDocument();
  });

  it('every row carries artwork next to its title (ticket 15)', () => {
    downloadedTracks = [
      {
        track_id: 't1',
        title: 'Midnight City',
        artist: 'M83',
        album: 'Hurry Up',
        file_path: '/files/t1.mp3',
        duration: 240,
      },
      {
        track_id: 't2',
        title: 'Blue Monday',
        artist: 'New Order',
        album: 'Power',
        file_path: '/files/t2.mp3',
        duration: 300,
      },
    ];

    render(DownloadsPage);

    const rows = screen.getAllByRole('listitem');
    expect(rows).toHaveLength(2);
    for (const row of rows) {
      // Artwork renders the cover <img>, or its icon fallback when there is
      // no cover — either way the row is never text-only.
      expect(row.querySelector('img, svg')).not.toBeNull();
      expect(row.textContent?.trim().length ?? 0).toBeGreaterThan(0);
    }
  });

  it('play button calls player.playLocalFile with track details', async () => {
    downloadedTracks = [
      {
        track_id: 't1',
        title: 'Midnight City',
        artist: 'M83',
        album: 'Hurry Up',
        file_path: '/files/t1.mp3',
        duration: 240,
      },
    ];

    const user = userEvent.setup();
    render(DownloadsPage);

    await user.click(screen.getByRole('button', { name: 'Play Midnight City' }));

    expect(mockPlayLocalFile).toHaveBeenCalledWith('/files/t1.mp3', 'Midnight City', 'M83');
  });

  it('row actions stay reachable without hover (ticket 44)', () => {
    downloadedTracks = [
      {
        track_id: 't1',
        title: 'Midnight City',
        artist: 'M83',
        album: 'Hurry Up',
        file_path: '/files/t1.mp3',
        duration: 240,
      },
    ];

    const { container } = render(DownloadsPage);
    const source = container.innerHTML;

    // Both functional controls must reveal on touch (no hover) and on
    // keyboard focus — otherwise they are invisible where they are tappable.
    const guarded = source.match(
      /opacity-0 group-hover:opacity-100 focus-within:opacity-100 \[@media\(hover:none\)\]:opacity-100/g,
    );
    expect(guarded).toHaveLength(2);

    // Accessible names carry the title so two rows are distinguishable.
    expect(screen.getByRole('button', { name: 'Play Midnight City' })).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Delete download of Midnight City' }),
    ).toBeInTheDocument();
  });

  it('delete button calls downloads.deleteDownload with track id', async () => {
    downloadedTracks = [
      {
        track_id: 't1',
        title: 'Midnight City',
        artist: 'M83',
        album: 'Hurry Up',
        file_path: '/files/t1.mp3',
        duration: 240,
      },
    ];

    const user = userEvent.setup();
    render(DownloadsPage);

    await user.click(screen.getByRole('button', { name: 'Delete download of Midnight City' }));

    expect(mockDeleteDownload).toHaveBeenCalledWith('t1');
  });

  it('shows storage usage when available', () => {
    storageUsage = { track_count: 12, cache_size_bytes: 52428800 };

    render(DownloadsPage);

    expect(screen.getByText('12 tracks')).toBeInTheDocument();
    expect(screen.getByText('50.0 MB')).toBeInTheDocument();
  });

  it('hides storage usage when track_count is 0', () => {
    storageUsage = { track_count: 0, cache_size_bytes: 0 };

    render(DownloadsPage);

    expect(screen.queryByText('0 tracks')).not.toBeInTheDocument();
  });

  it('shows active downloads with progress info', () => {
    activeDownloads = [
      {
        trackId: 'dl1',
        bytesDownloaded: 1048576,
        totalBytes: 4194304,
        title: 'So What',
      },
    ];

    render(DownloadsPage);

    expect(screen.getByText('Active')).toBeInTheDocument();
    expect(screen.getByText('So What')).toBeInTheDocument();
    expect(screen.getByText('1.0 MB / 4.0 MB')).toBeInTheDocument();
  });

  it('never renders a raw track id as an active row title', () => {
    // Progress events carry only the id, so a row enqueued without metadata
    // must degrade to a human phrase — not to the server key.
    activeDownloads = [{ trackId: 'dl1', bytesDownloaded: 0, totalBytes: 0 }];

    render(DownloadsPage);

    expect(screen.getByText('Untitled track')).toBeInTheDocument();
    expect(screen.queryByText('dl1')).not.toBeInTheDocument();
    expect(screen.getByRole('progressbar', { name: /Download progress for/ })).toBeInTheDocument();
    expect(
      screen.getByRole('progressbar', { name: 'Download progress for Untitled track' }),
    ).toBeInTheDocument();
  });

  it('hides active section when no active downloads', () => {
    render(DownloadsPage);
    expect(screen.queryByText('Active')).not.toBeInTheDocument();
  });

  it('loads the lists on mount and leaves the global listener to the layout', () => {
    const { unmount } = render(DownloadsPage);

    expect(mockInit).toHaveBeenCalledOnce();

    unmount();

    // Ticket 15: progress must keep flowing after leaving this page, so the
    // page never detaches the listener — the root layout's cleanup does.
    expect(mockDestroy).not.toHaveBeenCalled();
  });

  it('sort select forwards the choice to the store (ticket 31)', async () => {
    // The toolbar only renders once the list is non-empty (it sorts a list).
    downloadedTracks = [
      {
        track_id: 't1',
        title: 'Midnight City',
        artist: 'M83',
        album: 'Hurry Up',
        file_path: '/files/t1.mp3',
        duration: 240,
      },
    ];

    const user = userEvent.setup();
    render(DownloadsPage);

    await user.selectOptions(screen.getByLabelText('Sort downloads'), 'title');

    // New key adopts its default direction (title → asc), not the old key's.
    expect(mockSetSort).toHaveBeenCalledWith('title', 'asc');
  });
});
