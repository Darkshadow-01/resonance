// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';

const { mockPlayQueuedTrack, mockMoveTrack, mockRemoveFromQueue } = vi.hoisted(() => ({
  mockPlayQueuedTrack: vi.fn(),
  mockMoveTrack: vi.fn(),
  mockRemoveFromQueue: vi.fn(),
}));

let queue: {
  id: string;
  title: string;
  artist: string;
  duration: number;
  cover_art: string | null;
}[] = [];
let currentTrack: { id: string } | null = null;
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
      get skippedTrackIds() {
        return [];
      },
      moveTrack: mockMoveTrack,
      removeFromQueue: mockRemoveFromQueue,
      playQueuedTrack: mockPlayQueuedTrack,
    };
  },
}));

vi.mock('$lib/stores/auth.svelte', () => ({
  auth: { serverUrl: 'https://navidrome.example.com', token: 't', salt: 's' },
}));
vi.mock('$lib/services/coverart', () => ({ getCoverArtUrl: vi.fn(() => null) }));
vi.mock('$lib/utils/format', () => ({
  formatDuration: vi.fn((s: number) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`),
}));

import QueueList from '../QueueList.svelte';

/**
 * Item 8: the queue's data presentation was extracted so the `/queue` page and
 * the in-player sheet share one list. These pin the list itself — the sheet and
 * page tests pin the chrome around it.
 */
describe('QueueList', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    queue = [];
    currentTrack = null;
    isPlaying = false;
  });
  afterEach(() => cleanup());

  it('shows the empty state and no list when the queue is empty', () => {
    render(QueueList);

    expect(screen.getByText('Queue is empty')).toBeInTheDocument();
    expect(screen.queryByRole('list', { name: 'Queue' })).toBeNull();
  });

  it('announces the empty queue and offers the way out of it (designed empty states)', () => {
    // The hand-rolled empty state this replaced had no `role="status"`, so the
    // one moment a screen-reader user needed telling went unannounced — and it
    // offered nothing to do about it.
    render(QueueList);

    const status = screen.getByRole('status');
    expect(status).toHaveTextContent('Queue is empty');
    expect(status).toHaveAttribute('aria-live', 'polite');

    const browse = screen.getByRole('link', { name: 'Browse your library' });
    expect(browse).toHaveAttribute('href', '/');
  });

  it('renders the queue as an ordered list and plays a row on click', async () => {
    queue = [
      { id: 't1', title: 'First', artist: 'A', duration: 60, cover_art: null },
      { id: 't2', title: 'Second', artist: 'B', duration: 90, cover_art: null },
    ];
    render(QueueList);

    const list = screen.getByRole('list', { name: 'Queue' });
    expect(list.querySelectorAll('[role="listitem"]')).toHaveLength(2);

    await userEvent.click(screen.getByTitle('First — A'));
    expect(mockPlayQueuedTrack).toHaveBeenCalledTimes(1);
  });

  it('marks the currently playing row with aria-current', () => {
    queue = [{ id: 't1', title: 'First', artist: 'A', duration: 60, cover_art: null }];
    currentTrack = { id: 't1' };
    isPlaying = true;
    render(QueueList);

    expect(screen.getByRole('listitem')).toHaveAttribute('aria-current', 'true');
  });
});
