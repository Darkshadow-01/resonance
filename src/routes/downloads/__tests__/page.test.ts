// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';

const { mockPlayLocalFile, mockInit, mockDestroy, mockDeleteDownload, mockClearCache } = vi.hoisted(
  () => ({
    mockPlayLocalFile: vi.fn().mockResolvedValue(undefined),
    mockInit: vi.fn().mockResolvedValue(undefined),
    mockDestroy: vi.fn(),
    mockDeleteDownload: vi.fn().mockResolvedValue(undefined),
    mockClearCache: vi.fn().mockResolvedValue(undefined),
  }),
);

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
      init: mockInit,
      destroy: mockDestroy,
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

    await user.click(screen.getByRole('button', { name: 'Play track' }));

    expect(mockPlayLocalFile).toHaveBeenCalledWith('/files/t1.mp3', 'Midnight City', 'M83');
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

    await user.click(screen.getByRole('button', { name: 'Delete download' }));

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
    activeDownloads = [{ trackId: 'dl1', bytesDownloaded: 1048576, totalBytes: 4194304 }];

    render(DownloadsPage);

    expect(screen.getByText('Active')).toBeInTheDocument();
    expect(screen.getByText('dl1')).toBeInTheDocument();
    expect(screen.getByText('1.0 MB / 4.0 MB')).toBeInTheDocument();
  });

  it('hides active section when no active downloads', () => {
    render(DownloadsPage);
    expect(screen.queryByText('Active')).not.toBeInTheDocument();
  });

  it('calls downloads.init on mount and downloads.destroy on unmount', () => {
    const { unmount } = render(DownloadsPage);

    expect(mockInit).toHaveBeenCalledOnce();

    unmount();

    expect(mockDestroy).toHaveBeenCalledOnce();
  });
});
