// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, within } from '@testing-library/svelte';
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
let skippedIds: string[] = [];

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
      // Ticket 19 — tracks playback gave up on (read with `?.` by the panel
      // so older doubles without the field still render).
      get skippedTrackIds() {
        return skippedIds;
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
    skippedIds = [];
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

  it('marks a track playback gave up on as Skipped (never a silent drop)', () => {
    skippedIds = ['t2'];
    render(QueuePanel);

    expect(screen.getByText('Skipped')).toBeInTheDocument();
    // Only the failed track carries the mark.
    const skipped = screen.getByText('Skipped').closest('[role="listitem"]')!;
    expect(within(skipped).getByText('Song B')).toBeInTheDocument();
  });

  it('shows no Skipped mark when nothing failed', () => {
    render(QueuePanel);
    expect(screen.queryByText('Skipped')).not.toBeInTheDocument();
  });

  it('truncated queue text exposes its full text on hover', () => {
    render(QueuePanel);
    // The lines are `truncate`, so the full string only exists in the DOM —
    // title="" is the affordance that keeps it reachable.
    expect(screen.getByText('Song A')).toHaveAttribute('title', 'Song A');
    expect(screen.getByText('Artist A')).toHaveAttribute('title', 'Artist A');
  });

  it("first track's move-up control is marked disabled but keeps focus", () => {
    render(QueuePanel);
    const upButtons = screen.getAllByRole('button', { name: /^Move .* up$/ });
    expect(upButtons[0]).toHaveAttribute('aria-disabled', 'true');
    expect(upButtons[1]).not.toHaveAttribute('aria-disabled');
    expect(upButtons[2]).not.toHaveAttribute('aria-disabled');
    // aria-disabled rather than `disabled`: a disabled control is removed from
    // the tab order, so keyboard focus is dropped when it reaches one.
    expect(upButtons[0]).not.toBeDisabled();
  });

  it("last track's move-down control is marked disabled but keeps focus", () => {
    render(QueuePanel);
    const downButtons = screen.getAllByRole('button', { name: /^Move .* down$/ });
    expect(downButtons[0]).not.toHaveAttribute('aria-disabled');
    expect(downButtons[1]).not.toHaveAttribute('aria-disabled');
    expect(downButtons[2]).toHaveAttribute('aria-disabled', 'true');
    expect(downButtons[2]).not.toBeDisabled();
  });

  it('clicking a disabled move control is a no-op', async () => {
    const user = userEvent.setup();
    render(QueuePanel);

    await user.click(screen.getAllByRole('button', { name: /^Move .* up$/ })[0]);
    await user.click(
      screen.getAllByRole('button', { name: /^Move .* down$/ })[
        screen.getAllByRole('button', { name: /^Move .* down$/ }).length - 1
      ],
    );

    expect(mockMoveTrack).not.toHaveBeenCalled();
  });

  it('move and remove names identify their track', () => {
    render(QueuePanel);
    expect(screen.getByRole('button', { name: 'Move Song A up' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Move Song C down' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Remove Song B from queue' })).toBeInTheDocument();
  });

  it('clicking up calls player.moveTrack with correct indices', async () => {
    const user = userEvent.setup();
    render(QueuePanel);

    const upButtons = screen.getAllByRole('button', { name: /^Move .* up$/ });
    await user.click(upButtons[2]);

    expect(mockMoveTrack).toHaveBeenCalledWith(2, 1);
  });

  it('clicking down calls player.moveTrack with correct indices', async () => {
    const user = userEvent.setup();
    render(QueuePanel);

    const downButtons = screen.getAllByRole('button', { name: /^Move .* down$/ });
    await user.click(downButtons[0]);

    expect(mockMoveTrack).toHaveBeenCalledWith(0, 1);
  });

  it('clicking remove calls player.removeFromQueue', async () => {
    const user = userEvent.setup();
    render(QueuePanel);

    const removeButtons = screen.getAllByRole('button', { name: /^Remove .* from queue$/ });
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

describe('QueuePanel touch affordances (ticket 29.4)', () => {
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
    ];
    currentTrack = null;
    isPlaying = false;
    skippedIds = [];
  });

  afterEach(() => cleanup());

  it('hover-gated controls stay visible on touch devices (no hover cursor)', () => {
    render(QueuePanel);

    // Both clusters are opacity-0 until hover/focus — on a touch device there
    // is no hover, so each carries the no-hover media fallback.
    const remove = screen.getByRole('button', { name: /^Remove .* from queue$/ });
    expect(remove.className).toContain('[@media(hover:none)]:opacity-100');

    const moveUp = screen.getAllByRole('button', { name: /^Move .* up$/ })[0]!;
    const cluster = moveUp.closest('div[class*="opacity-0"]')!;
    expect(cluster.className).toContain('[@media(hover:none)]:opacity-100');
  });
});
