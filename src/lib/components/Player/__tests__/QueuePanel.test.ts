// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';

const { mockMoveTrack, mockRemoveFromQueue, mockPlayQueuedTrack, mockClearQueue } = vi.hoisted(
  () => ({
    mockMoveTrack: vi.fn(),
    mockRemoveFromQueue: vi.fn(),
    mockPlayQueuedTrack: vi.fn(),
    mockClearQueue: vi.fn(),
  }),
);

let queue: {
  id: string;
  url: string;
  title: string;
  artist: string;
  duration: number;
  cover_art: string | null;
  starred: string | null;
}[] = [];
let currentTrack: { id: string; title: string; artist: string } | null = null;
let isPlaying = false;

vi.mock('$lib/stores/player.svelte', () => ({
  get player() {
    return {
      get queue() {
        return queue;
      },
      get currentTrack() {
        return currentTrack;
      },
      get isPlaying() {
        return isPlaying;
      },
      moveTrack: mockMoveTrack,
      removeFromQueue: mockRemoveFromQueue,
      playQueuedTrack: mockPlayQueuedTrack,
      clearQueue: mockClearQueue,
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
}));

vi.mock('$lib/utils/format', () => ({
  formatDuration: vi.fn(
    (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`,
  ),
}));

import QueuePanel from '../QueuePanel.svelte';

describe('QueuePanel', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    queue = [
      {
        id: 't1',
        url: 'http://s/t1',
        title: 'Song A',
        artist: 'Artist A',
        duration: 180,
        cover_art: null,
        starred: null,
      },
      {
        id: 't2',
        url: 'http://s/t2',
        title: 'Song B',
        artist: 'Artist B',
        duration: 240,
        cover_art: null,
        starred: null,
      },
      {
        id: 't3',
        url: 'http://s/t3',
        title: 'Song C',
        artist: 'Artist C',
        duration: 300,
        cover_art: null,
        starred: null,
      },
    ];
    currentTrack = null;
    isPlaying = false;
  });

  afterEach(() => {
    cleanup();
  });

  it('renders the queue heading and track count', () => {
    render(QueuePanel);
    const heading = screen.getByText('Up Next');
    expect(heading).toBeInTheDocument();
    // review finding 4 — queue titles sit on the shared serif heading tier
    expect(heading.tagName).toBe('H3');
    expect(heading.className).toContain('heading-serif');
    expect(screen.getByText('3 tracks')).toBeInTheDocument();
  });

  it('shows empty state when queue is empty', () => {
    queue = [];
    render(QueuePanel);
    expect(screen.getByText('Queue is empty')).toBeInTheDocument();
  });

  it('renders all tracks with titles', () => {
    render(QueuePanel);
    expect(screen.getByText('Song A')).toBeInTheDocument();
    expect(screen.getByText('Song B')).toBeInTheDocument();
    expect(screen.getByText('Song C')).toBeInTheDocument();
  });

  it('up button is disabled for the first track', () => {
    render(QueuePanel);
    const upButtons = screen.getAllByRole('button', { name: 'Move up' });
    expect(upButtons[0]).toBeDisabled();
    expect(upButtons[1]).not.toBeDisabled();
    expect(upButtons[2]).not.toBeDisabled();
  });

  it('down button is disabled for the last track', () => {
    render(QueuePanel);
    const downButtons = screen.getAllByRole('button', { name: 'Move down' });
    expect(downButtons[0]).not.toBeDisabled();
    expect(downButtons[1]).not.toBeDisabled();
    expect(downButtons[2]).toBeDisabled();
  });

  it('clicking up calls player.moveTrack with correct indices', async () => {
    const user = userEvent.setup();
    render(QueuePanel);

    const upButtons = screen.getAllByRole('button', { name: 'Move up' });
    await user.click(upButtons[2]);

    expect(mockMoveTrack).toHaveBeenCalledWith(2, 1);
  });

  it('clicking down calls player.moveTrack with correct indices', async () => {
    const user = userEvent.setup();
    render(QueuePanel);

    const downButtons = screen.getAllByRole('button', { name: 'Move down' });
    await user.click(downButtons[0]);

    expect(mockMoveTrack).toHaveBeenCalledWith(0, 1);
  });

  it('clicking remove calls player.removeFromQueue', async () => {
    const user = userEvent.setup();
    render(QueuePanel);

    const removeButtons = screen.getAllByRole('button', { name: 'Remove from queue' });
    await user.click(removeButtons[1]);

    expect(mockRemoveFromQueue).toHaveBeenCalledWith(1);
  });

  it('clicking clear calls player.clearQueue', async () => {
    const user = userEvent.setup();
    render(QueuePanel);

    const clearButton = screen.getByRole('button', { name: 'Clear queue' });
    await user.click(clearButton);

    expect(mockClearQueue).toHaveBeenCalledTimes(1);
  });

  it('does not render clear button when queue is empty', () => {
    queue = [];
    render(QueuePanel);
    expect(screen.queryByRole('button', { name: 'Clear queue' })).not.toBeInTheDocument();
  });
});
