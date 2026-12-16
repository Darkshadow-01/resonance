// @vitest-environment jsdom
import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest';

const mockPlayer = vi.hoisted(() => ({
  isPlaying: true,
  currentTime: 0,
  duration: 120,
  currentTrack: { id: 't1', title: 'Track 1', artist: 'Artist', duration: 120 },
  togglePlay: vi.fn(),
  setSleepGainMultiplier: vi.fn(),
}));

const mockShowToast = vi.hoisted(() => vi.fn());

vi.mock('../player.svelte', () => ({
  player: mockPlayer,
}));

vi.mock('../toast.svelte', () => ({
  toast: { showToast: mockShowToast },
}));

import { SleepTimerStore } from '../sleepTimer.svelte';

describe('SleepTimerStore', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.clearAllMocks();
    mockPlayer.isPlaying = true;
    mockPlayer.currentTime = 0;
    mockPlayer.duration = 120;
    mockPlayer.currentTrack = { id: 't1', title: 'Track 1', artist: 'Artist', duration: 120 };
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('counts down, ramps volume over final 15 seconds, and pauses playback on completion', () => {
    const timer = new SleepTimerStore();
    timer.start(15);
    expect(timer.active).toBe(true);
    expect(timer.remainingSec).toBe(900);

    vi.advanceTimersByTime(885_000);
    expect(timer.remainingSec).toBe(15);
    expect(timer.isFading).toBe(true);

    vi.advanceTimersByTime(5_000);
    expect(timer.remainingSec).toBe(10);
    expect(mockPlayer.setSleepGainMultiplier).toHaveBeenLastCalledWith(10 / 15);

    vi.advanceTimersByTime(10_000);
    expect(timer.active).toBe(false);
    expect(mockPlayer.togglePlay).toHaveBeenCalledTimes(1);
    expect(mockPlayer.setSleepGainMultiplier).toHaveBeenLastCalledWith(1);
    expect(mockShowToast).toHaveBeenCalledWith(
      expect.objectContaining({ title: 'Sleep timer ended' }),
    );
  });

  it('supports extending and cancelling safely', () => {
    const timer = new SleepTimerStore();
    timer.start(15);
    timer.extend(15);
    expect(timer.remainingSec).toBe(1800);

    timer.cancel();
    expect(timer.active).toBe(false);
    expect(timer.remainingSec).toBe(0);
    expect(mockPlayer.setSleepGainMultiplier).toHaveBeenLastCalledWith(1);
  });

  it('pauses at end of track in end_of_track mode', () => {
    const timer = new SleepTimerStore();
    timer.start('end_of_track');
    expect(timer.formattedRemaining).toBe('End of track');

    mockPlayer.currentTrack = { id: 't2', title: 'Track 2', artist: 'Artist', duration: 180 };
    vi.advanceTimersByTime(1000);

    expect(mockPlayer.togglePlay).toHaveBeenCalledTimes(1);
    expect(timer.active).toBe(false);
  });
});
