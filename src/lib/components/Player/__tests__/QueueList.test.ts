// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { tick } from 'svelte';
import { render, screen, cleanup, within } from '@testing-library/svelte';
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

function makeDataTransfer() {
  const store: Record<string, string> = {};
  return {
    effectAllowed: 'all',
    dropEffect: 'none',
    setData: vi.fn((k: string, v: string) => {
      store[k] = v;
    }),
    getData: vi.fn((k: string) => store[k] ?? ''),
  };
}

/** Let the async write and its announcement settle. */
const flushAsync = () => new Promise((resolve) => setTimeout(resolve, 20));

async function dispatchDrag(
  target: Element,
  type: 'dragstart' | 'dragover' | 'drop' | 'dragend',
  dataTransfer: ReturnType<typeof makeDataTransfer>,
  clientY = 0,
) {
  const ev = new MouseEvent(type, { bubbles: true, cancelable: true, clientY });
  Object.defineProperty(ev, 'dataTransfer', { value: dataTransfer });
  target.dispatchEvent(ev);
  await tick();
  await flushAsync();
}

/**
 * Item 8: the queue's data presentation was extracted so the `/queue` page and
 * the in-player sheet share one list. These pin the list itself — the sheet and
 * page tests pin the chrome around it.
 */
describe('QueueList', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockMoveTrack.mockResolvedValue(undefined);
    mockRemoveFromQueue.mockResolvedValue(undefined);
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

  it('preserves accessible chevron reorder controls and announces the move', async () => {
    queue = [
      { id: 't1', title: 'First', artist: 'A', duration: 60, cover_art: null },
      { id: 't2', title: 'Second', artist: 'B', duration: 90, cover_art: null },
    ];
    render(QueueList);

    expect(screen.getByRole('button', { name: 'Move First up' })).toHaveAttribute(
      'aria-disabled',
      'true',
    );
    expect(screen.getByRole('button', { name: 'Move Second down' })).toHaveAttribute(
      'aria-disabled',
      'true',
    );

    await userEvent.click(screen.getByRole('button', { name: 'Move First down' }));
    await flushAsync();
    expect(mockMoveTrack).toHaveBeenCalledWith(0, 1);
    expect(screen.getByRole('status')).toHaveTextContent('Moved First from position 1 to 2 of 2.');
  });

  it('reorders a single track via drag-and-drop and announces the change', async () => {
    queue = [
      { id: 't1', title: 'First', artist: 'A', duration: 60, cover_art: null },
      { id: 't2', title: 'Second', artist: 'B', duration: 90, cover_art: null },
      { id: 't3', title: 'Third', artist: 'C', duration: 120, cover_art: null },
    ];
    render(QueueList);

    const rows = screen.getAllByRole('listitem');
    const dt = makeDataTransfer();
    vi.spyOn(rows[2]!, 'getBoundingClientRect').mockReturnValue({
      top: 100,
      height: 40,
      bottom: 140,
      left: 0,
      right: 300,
      width: 300,
      x: 0,
      y: 100,
      toJSON: () => {},
    });

    await dispatchDrag(rows[0]!, 'dragstart', dt, 10);
    await dispatchDrag(rows[2]!, 'dragover', dt, 135);
    await dispatchDrag(rows[2]!, 'drop', dt, 135);

    expect(mockMoveTrack).toHaveBeenCalledWith(0, 2);
    expect(screen.getByRole('status')).toHaveTextContent('Moved First from position 1 to 3 of 3.');
  });

  it('supports Shift+click range selection, batch move, block DnD, and batch removal', async () => {
    const user = userEvent.setup();
    queue = [
      { id: 't1', title: 'First', artist: 'A', duration: 60, cover_art: null },
      { id: 't2', title: 'Second', artist: 'B', duration: 90, cover_art: null },
      { id: 't3', title: 'Third', artist: 'C', duration: 120, cover_art: null },
      { id: 't4', title: 'Fourth', artist: 'D', duration: 150, cover_art: null },
    ];
    render(QueueList);

    const firstBox = screen.getByRole('checkbox', { name: 'Select First' });
    const thirdBox = screen.getByRole('checkbox', { name: 'Select Third' });

    await user.click(firstBox);
    expect(firstBox).toHaveAttribute('aria-checked', 'true');

    await user.keyboard('{Shift>}');
    await user.click(thirdBox);
    await user.keyboard('{/Shift}');

    expect(screen.getByRole('checkbox', { name: 'Select Second' })).toHaveAttribute(
      'aria-checked',
      'true',
    );
    expect(thirdBox).toHaveAttribute('aria-checked', 'true');

    const batchBar = screen.getByRole('region', { name: 'Queue selection actions' });
    expect(within(batchBar).getByText('3 selected')).toBeInTheDocument();

    await user.click(
      within(batchBar).getByRole('button', { name: 'Move selected tracks to bottom' }),
    );
    await flushAsync();
    expect(mockMoveTrack).toHaveBeenCalled();
    expect(screen.getByRole('status')).toHaveTextContent('Moved 3 tracks to bottom of queue.');

    // Clear selection, re-select row 2 & 3, and batch remove in descending index order.
    await user.click(within(batchBar).getByRole('button', { name: 'Clear selection' }));
    expect(screen.queryByRole('region', { name: 'Queue selection actions' })).toBeNull();

    await user.click(screen.getByRole('checkbox', { name: 'Select Second' }));
    await user.click(screen.getByRole('checkbox', { name: 'Select Fourth' }));
    await user.click(screen.getByRole('button', { name: 'Remove selected tracks from queue' }));
    await flushAsync();

    expect(mockRemoveFromQueue.mock.calls).toEqual([[3], [1]]);
    expect(screen.getByRole('status')).toHaveTextContent('Removed 2 tracks. 2 tracks remaining.');
  });

  it('moves multi-selected rows together when dragged onto another position', async () => {
    const user = userEvent.setup();
    queue = [
      { id: 't1', title: 'First', artist: 'A', duration: 60, cover_art: null },
      { id: 't2', title: 'Second', artist: 'B', duration: 90, cover_art: null },
      { id: 't3', title: 'Third', artist: 'C', duration: 120, cover_art: null },
    ];
    render(QueueList);

    await user.click(screen.getByRole('checkbox', { name: 'Select First' }));
    await user.click(screen.getByRole('checkbox', { name: 'Select Second' }));

    const rows = screen.getAllByRole('listitem');
    const dt = makeDataTransfer();
    vi.spyOn(rows[2]!, 'getBoundingClientRect').mockReturnValue({
      top: 100,
      height: 40,
      bottom: 140,
      left: 0,
      right: 300,
      width: 300,
      x: 0,
      y: 100,
      toJSON: () => {},
    });

    await dispatchDrag(rows[0]!, 'dragstart', dt, 10);
    await dispatchDrag(rows[2]!, 'dragover', dt, 135);
    await dispatchDrag(rows[2]!, 'drop', dt, 135);

    expect(mockMoveTrack).toHaveBeenCalled();
    expect(screen.getByRole('status')).toHaveTextContent('Moved 2 tracks after position 3.');
  });
});
