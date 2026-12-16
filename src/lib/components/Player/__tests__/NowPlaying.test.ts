// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, fireEvent } from '@testing-library/svelte';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

let currentTime = 60;
let duration = 300;
let volume = 1;
let supportsVolume = true;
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
      get supportsVolume() {
        return supportsVolume;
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
    supportsVolume = true;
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
    render(NowPlaying, { props: { onExpand: vi.fn() } });
    expect(screen.getByText('Test Song')).toBeInTheDocument();
    expect(screen.getByText('Test Artist')).toBeInTheDocument();
    expect(screen.getByText('1:00')).toBeInTheDocument();
  });

  it('keeps the full track text reachable when the title truncates', () => {
    render(NowPlaying, { props: { onExpand: vi.fn() } });
    expect(screen.getByText('Test Song')).toHaveAttribute('title', 'Test Song');
    expect(screen.getByText('Test Artist')).toHaveAttribute('title', 'Test Artist');
  });

  it('announces the current track in a live region (item 9)', () => {
    render(NowPlaying, { props: { onExpand: vi.fn() } });

    const region = screen.getByRole('status');
    expect(region).toHaveAttribute('aria-live', 'polite');
    expect(region).toHaveTextContent('Now playing: Test Song by Test Artist');
  });

  it('mounts the live region even with nothing playing, so a later change can be announced', () => {
    currentTrack = null;
    render(NowPlaying, { props: { onExpand: vi.fn() } });

    // The region is created *before* its content: a region that appears
    // together with its text is not reliably announced, only a change to an
    // existing one is. The dock itself is still absent with no track.
    const region = screen.getByRole('status');
    expect(region).toHaveAttribute('aria-live', 'polite');
    expect(region.textContent?.trim()).toBe('');
    expect(screen.queryByLabelText('Open full player')).toBeNull();
  });

  it('renders seek bar with role slider', () => {
    render(NowPlaying, { props: { onExpand: vi.fn() } });
    const sliders = screen.getAllByRole('slider');
    expect(sliders.length).toBeGreaterThanOrEqual(1);
    const seekBar = sliders[0];
    expect(seekBar).toHaveAttribute('aria-label', 'Seek');
    expect(seekBar).toHaveAttribute('aria-valuenow', '20');
  });

  it('seek slider announces its position and owns the coarse key set', () => {
    render(NowPlaying, { props: { onExpand: vi.fn() } });
    const seekBar = screen.getAllByRole('slider')[0];
    expect(seekBar).toHaveAttribute('aria-valuetext', '1:00 of 5:00');

    seekBar.focus();
    fireEvent.keyDown(seekBar, { key: 'PageUp' });
    expect(mockSeek).toHaveBeenLastCalledWith(70);
    fireEvent.keyDown(seekBar, { key: 'Home' });
    expect(mockSeek).toHaveBeenLastCalledWith(0);
    // Handled keys are consumed, so the dock's own page does not scroll.
    const handled = new KeyboardEvent('keydown', { key: 'End', bubbles: true, cancelable: true });
    seekBar.dispatchEvent(handled);
    expect(handled.defaultPrevented).toBe(true);
    expect(mockSeek).toHaveBeenLastCalledWith(300);
  });

  it('volume slider paints its own track and thumb', () => {
    // `appearance: none` strips the UA track *and* thumb, so without these
    // rules the control was a dead bar with no knob and no fill. The rules
    // moved to the shared VolumeControl (ticket 42) — one file, one vocabulary.
    const source = readFileSync(
      resolve(process.cwd(), 'src/lib/components/Player/VolumeControl.svelte'),
      'utf8',
    );
    expect(source).toContain('::-webkit-slider-thumb');
    expect(source).toContain('::-webkit-slider-runnable-track');
    expect(source).toContain('::-moz-range-progress');
    expect(source).toContain('::-moz-range-thumb');
    // The fill follows the live value rather than a hardcoded colour.
    expect(source).toContain('var(--vol');
  });

  it('renders volume slider', () => {
    render(NowPlaying, { props: { onExpand: vi.fn() } });
    const sliders = screen.getAllByRole('slider');
    expect(sliders.length).toBe(2);
    const volumeSlider = sliders[1];
    expect(volumeSlider).toBeInTheDocument();
  });

  it('volume slider is enabled when the controller supports volume', () => {
    render(NowPlaying, { props: { onExpand: vi.fn() } });
    const volumeSlider = screen.getAllByRole('slider')[1];
    expect(volumeSlider).not.toBeDisabled();
    expect(volumeSlider).not.toHaveAttribute('aria-describedby');
  });

  it('disables the slider WITH an explanation when volume is unsupported (ticket 22)', () => {
    // Native-audio platforms advertise supportsVolume=false — the UI must
    // reflect it rather than shipping a dead slider that swallows drags.
    supportsVolume = false;
    render(NowPlaying, { props: { onExpand: vi.fn() } });

    const volumeSlider = screen.getAllByRole('slider')[1];
    expect(volumeSlider).toBeDisabled();
    expect(volumeSlider).toHaveAttribute('aria-describedby', 'dock-volume-unavailable-note');

    // The id is prefixed per mount (ticket 42) so the dock and the full
    // player — which are in the DOM at the same time — cannot collide.
    const note = document.getElementById('dock-volume-unavailable-note');
    expect(note).toHaveTextContent(/native audio player/);
    // The explanation is also reachable as a tooltip on the control group.
    expect(volumeSlider.parentElement).toHaveAttribute('title', note!.textContent!);
  });

  it('exposes exactly one dedicated expand control, distinct from transport', () => {
    render(NowPlaying, { props: { onExpand: vi.fn() } });
    const expanders = screen.getAllByRole('button', { name: 'Open full player' });
    expect(expanders).toHaveLength(1);
    // Transport controls keep their own labels and are separate elements.
    expect(screen.getByRole('button', { name: 'Play' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Previous track' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Next track' })).toBeInTheDocument();
    // No interactive element may contain another one.
    for (const btn of document.querySelectorAll('button')) {
      expect(btn.querySelector('button, a, [role="button"], input, select')).toBeNull();
    }
  });

  it('expand control calls onExpand with itself as the focus anchor', async () => {
    const onExpand = vi.fn();
    render(NowPlaying, { props: { onExpand } });
    const expander = screen.getByRole('button', { name: 'Open full player' });
    await fireEvent.click(expander);
    expect(onExpand).toHaveBeenCalledTimes(1);
    expect(onExpand).toHaveBeenCalledWith(expander);
  });

  it('transport controls do not trigger onExpand', async () => {
    const onExpand = vi.fn();
    render(NowPlaying, { props: { onExpand } });
    await fireEvent.click(screen.getByRole('button', { name: 'Play' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Previous track' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Next track' }));
    expect(onExpand).not.toHaveBeenCalled();
  });

  it('omits Acoustic Comfort and Sleep Timer controls from the dock', () => {
    render(NowPlaying, { props: { onExpand: vi.fn() } });
    expect(screen.queryByRole('button', { name: 'Acoustic Comfort' })).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Sleep Timer' })).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Toggle companion panel' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Open full player' })).toBeInTheDocument();
  });
});
