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

  it('reorders a row via HTML5 drag-and-drop and announces the new position', async () => {
    const { fireEvent } = await import('@testing-library/svelte');
    queue = [
      { id: 't1', title: 'First', artist: 'A', duration: 60, cover_art: null },
      { id: 't2', title: 'Second', artist: 'B', duration: 90, cover_art: null },
      { id: 't3', title: 'Third', artist: 'C', duration: 120, cover_art: null },
    ];
    render(QueueList);

    const rows = screen.getAllByRole('listitem');
    const dt = {
      effectAllowed: 'none',
      dropEffect: 'none',
      setData: vi.fn(),
      getData: vi.fn(() => '0'),
    };

    await fireEvent.dragStart(rows[0]!, { dataTransfer: dt });
    await fireEvent.dragOver(rows[2]!, { dataTransfer: dt });
    await fireEvent.drop(rows[2]!, { dataTransfer: dt });

    expect(mockMoveTrack).toHaveBeenCalledWith(0, 2);
    expect(screen.getByRole('status')).toHaveTextContent('Moved First to position 3 of 3');
  });

  it('supports Shift+Click range selection, Play next, and descending batch removal', async () => {
    const { fireEvent } = await import('@testing-library/svelte');
    const user = userEvent.setup();
    queue = [
      { id: 't1', title: 'First', artist: 'A', duration: 60, cover_art: null },
      { id: 't2', title: 'Second', artist: 'B', duration: 90, cover_art: null },
      { id: 't3', title: 'Third', artist: 'C', duration: 120, cover_art: null },
      { id: 't4', title: 'Fourth', artist: 'D', duration: 150, cover_art: null },
    ];
    currentTrack = { id: 't1' };
    render(QueueList);

    const cb2 = screen.getByRole('checkbox', { name: 'Select Second' });
    const cb4 = screen.getByRole('checkbox', { name: 'Select Fourth' });

    await user.click(cb2);
    expect(screen.getByRole('region', { name: 'Queue selection actions' })).toHaveTextContent(
      '1 selected',
    );

    await fireEvent.click(cb4, { shiftKey: true });
    expect(screen.getByRole('region', { name: 'Queue selection actions' })).toHaveTextContent(
      '3 selected',
    );

    await user.click(screen.getByRole('button', { name: 'Play selected next' }));
    expect(mockMoveTrack).toHaveBeenCalledTimes(0);

    // Re-select indices [2, 3] and move them next (after current index 0 -> slot 1).
    await user.click(screen.getByRole('checkbox', { name: 'Select Third' }));
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Select Fourth' }), {
      shiftKey: true,
    });
    await user.click(screen.getByRole('button', { name: 'Play selected next' }));
    expect(mockMoveTrack).toHaveBeenNthCalledWith(1, 2, 1);
    expect(mockMoveTrack).toHaveBeenNthCalledWith(2, 3, 2);
    expect(screen.getByRole('status')).toHaveTextContent('Moved 2 tracks to play next');

    // Re-select first and last rows, then batch remove -> descending indices [3, 0].
    await user.click(screen.getByRole('checkbox', { name: 'Select First' }));
    await user.click(screen.getByRole('checkbox', { name: 'Select Fourth' }));
    await user.click(screen.getByRole('button', { name: 'Remove selected from queue' }));

    expect(mockRemoveFromQueue.mock.calls).toEqual([[3], [0]]);
    expect(screen.getByRole('status')).toHaveTextContent('Removed 2 tracks from queue');
  });

  it('announces keyboard/button reorder moves via polite live region', async () => {
    const user = userEvent.setup();
    queue = [
      { id: 't1', title: 'First', artist: 'A', duration: 60, cover_art: null },
      { id: 't2', title: 'Second', artist: 'B', duration: 90, cover_art: null },
    ];
    render(QueueList);

    await user.click(screen.getByRole('button', { name: 'Move First down' }));
    expect(mockMoveTrack).toHaveBeenCalledWith(0, 1);
    const live = screen.getByRole('status');
    expect(live).toHaveAttribute('aria-live', 'polite');
    expect(live).toHaveTextContent('Moved First to position 2 of 2');
  });

  it('passes axe-core accessibility rules with multi-select active', async () => {
    const axe = (await import('axe-core')).default;
    const user = userEvent.setup();
    queue = [
      { id: 't1', title: 'First', artist: 'A', duration: 60, cover_art: null },
      { id: 't2', title: 'Second', artist: 'B', duration: 90, cover_art: null },
    ];
    const { container } = render(QueueList);
    await user.click(screen.getByRole('checkbox', { name: 'Select First' }));

    const results = await axe.run(container, {
      runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'] },
      rules: { 'color-contrast': { enabled: false } },
    });
    expect(results.violations).toEqual([]);
  });
});
