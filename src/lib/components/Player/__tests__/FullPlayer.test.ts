// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, fireEvent } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';

let currentTime = 60;
let duration = 300;
let buffered: { start: number; end: number }[] = [];
let currentTrack: {
  id: string;
  title: string;
  artist: string;
  cover_art: string | null;
  starred: string | null;
} | null = null;
let playbackRate = 1;

const { mockSeek, mockSetPlaybackRate } = vi.hoisted(() => ({
  mockSeek: vi.fn(),
  mockSetPlaybackRate: vi.fn(),
}));

vi.mock('$lib/stores/player.svelte', () => ({
  get player() {
    return {
      get currentTime() {
        return currentTime;
      },
      get duration() {
        return duration;
      },
      get buffered() {
        return buffered;
      },
      get currentTrack() {
        return currentTrack;
      },
      get isPlaying() {
        return false;
      },
      get shuffle() {
        return false;
      },
      get repeat() {
        return 'off';
      },
      get playbackRate() {
        return playbackRate;
      },
      seek: mockSeek,
      setPlaybackRate: mockSetPlaybackRate,
      togglePlay: vi.fn(),
      playNext: vi.fn(),
      playPrevious: vi.fn(),
      toggleShuffle: vi.fn(),
      toggleRepeat: vi.fn(),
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
  handleImageError: vi.fn(),
}));

vi.mock('$lib/utils/format', () => ({
  formatDuration: vi.fn(
    (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`,
  ),
}));

vi.mock('$lib/components/Common/StarButton.svelte', () => ({
  default: function StubStarButton() {
    return { $$render: () => '' };
  },
}));

vi.mock('./QueuePanel.svelte', () => ({
  default: function StubQueuePanel() {
    return { $$render: () => '' };
  },
}));

import FullPlayer from '../FullPlayer.svelte';

describe('FullPlayer', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    currentTime = 60;
    duration = 300;
    buffered = [];
    playbackRate = 1;
    currentTrack = {
      id: 't1',
      title: 'Test Song',
      artist: 'Test Artist',
      cover_art: null,
      starred: null,
    };
  });

  afterEach(() => {
    cleanup();
  });

  it('renders track info and time display', () => {
    render(FullPlayer, { props: { onClose: vi.fn() } });
    expect(screen.getByText('Test Song')).toBeInTheDocument();
    expect(screen.getByText('Test Artist')).toBeInTheDocument();
    expect(screen.getByText('1:00')).toBeInTheDocument();
    expect(screen.getByText('-4:00')).toBeInTheDocument();
  });

  it('renders seek bar with slider role', () => {
    render(FullPlayer, { props: { onClose: vi.fn() } });
    expect(screen.getByRole('slider', { name: 'Seek' })).toBeInTheDocument();
  });

  it('commits seek on pointerup, not pointerdown', async () => {
    render(FullPlayer, { props: { onClose: vi.fn() } });

    const seekBar = screen.getByRole('slider', { name: 'Seek' });
    const rect = { left: 0, width: 200, top: 0, right: 200, bottom: 16, height: 16 };
    vi.spyOn(seekBar, 'getBoundingClientRect').mockReturnValue(rect as DOMRect);

    await fireEvent.pointerDown(seekBar, { clientX: 100, pointerId: 1 });
    expect(mockSeek).not.toHaveBeenCalled();

    await fireEvent.pointerUp(seekBar, { clientX: 100, pointerId: 1 });
    expect(mockSeek).toHaveBeenCalledWith(150);
  });

  it('updates drag preview on pointermove without seeking', async () => {
    render(FullPlayer, { props: { onClose: vi.fn() } });

    const seekBar = screen.getByRole('slider', { name: 'Seek' });
    const rect = { left: 0, width: 200, top: 0, right: 200, bottom: 16, height: 16 };
    vi.spyOn(seekBar, 'getBoundingClientRect').mockReturnValue(rect as DOMRect);

    await fireEvent.pointerDown(seekBar, { clientX: 50, pointerId: 1 });
    await fireEvent.pointerMove(seekBar, { clientX: 150, pointerId: 1 });
    expect(mockSeek).not.toHaveBeenCalled();

    await fireEvent.pointerUp(seekBar, { clientX: 150, pointerId: 1 });
    expect(mockSeek).toHaveBeenCalledTimes(1);
    expect(mockSeek).toHaveBeenCalledWith(225);
  });

  it('calls seek on keyboard ArrowRight', async () => {
    const user = userEvent.setup();
    render(FullPlayer, { props: { onClose: vi.fn() } });

    const seekBar = screen.getByRole('slider', { name: 'Seek' });
    await user.click(seekBar);
    await user.keyboard('{ArrowRight}');

    expect(mockSeek).toHaveBeenCalledWith(65);
  });

  it('calls seek on keyboard ArrowLeft', async () => {
    const user = userEvent.setup();
    render(FullPlayer, { props: { onClose: vi.fn() } });

    const seekBar = screen.getByRole('slider', { name: 'Seek' });
    await user.click(seekBar);
    await user.keyboard('{ArrowLeft}');

    expect(mockSeek).toHaveBeenCalledWith(55);
  });

  it('renders speed button with default 1x', () => {
    render(FullPlayer, { props: { onClose: vi.fn() } });
    expect(screen.getByRole('button', { name: 'Playback speed' })).toHaveTextContent('1x');
  });

  it('calls setPlaybackRate on speed button click', async () => {
    render(FullPlayer, { props: { onClose: vi.fn() } });
    const btn = screen.getByRole('button', { name: 'Playback speed' });
    await fireEvent.click(btn);
    expect(mockSetPlaybackRate).toHaveBeenCalled();
  });

  it('highlights speed button when non-default', () => {
    playbackRate = 1.5;
    render(FullPlayer, { props: { onClose: vi.fn() } });
    const btn = screen.getByRole('button', { name: 'Playback speed' });
    expect(btn).toHaveTextContent('1.5x');
  });
});
