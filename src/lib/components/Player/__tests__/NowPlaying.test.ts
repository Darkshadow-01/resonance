// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, fireEvent } from '@testing-library/svelte';

let currentTime = 60;
let duration = 300;
let volume = 1;
let buffered: { start: number; end: number }[] = [];
let currentTrack: {
  id: string;
  title: string;
  artist: string;
  cover_art: string | null;
  starred: string | null;
} | null = null;

const { mockSeek, mockSetVolume } = vi.hoisted(() => ({
  mockSeek: vi.fn(),
  mockSetVolume: vi.fn(),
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
      get volume() {
        return volume;
      },
      seek: mockSeek,
      setVolume: mockSetVolume,
      togglePlay: vi.fn(),
      playNext: vi.fn(),
      playPrevious: vi.fn(),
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

import NowPlaying from '../NowPlaying.svelte';

describe('NowPlaying', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    currentTime = 60;
    duration = 300;
    volume = 1;
    buffered = [];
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
    render(NowPlaying);
    expect(screen.getByText('Test Song')).toBeInTheDocument();
    expect(screen.getByText('Test Artist')).toBeInTheDocument();
    expect(screen.getByText('1:00')).toBeInTheDocument();
  });

  it('renders seek input with correct attributes', () => {
    render(NowPlaying);
    const sliders = screen.getAllByRole('slider');
    const seekInput = sliders[0];
    expect(seekInput).toHaveAttribute('min', '0');
    expect(seekInput).toHaveAttribute('max', '300');
  });

  it('calls seek on input change', async () => {
    render(NowPlaying);
    const sliders = screen.getAllByRole('slider');
    const seekInput = sliders[0];
    await fireEvent.input(seekInput, { target: { value: '120' } });
    expect(mockSeek).toHaveBeenCalledWith(120);
  });

  it('renders volume slider', () => {
    render(NowPlaying);
    const sliders = screen.getAllByRole('slider');
    expect(sliders.length).toBe(2);
  });

  it('calls setVolume on volume input change', async () => {
    render(NowPlaying);
    const sliders = screen.getAllByRole('slider');
    const volumeSlider = sliders[1];
    await fireEvent.input(volumeSlider, { target: { value: '0.5' } });
    expect(mockSetVolume).toHaveBeenCalledWith(0.5);
  });
});
