// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, fireEvent } from '@testing-library/svelte';
import { tick } from 'svelte';
import userEvent from '@testing-library/user-event';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

// The amber CTA's declarations live in the stylesheet now (`.btn-primary`
// instead of an inline triple per call site), so the decision-13 contract is
// asserted against the source that actually ships. Resolved from the project
// root: `import.meta.url` is not a `file:` URL under Vitest's transform, so
// `new URL(..., import.meta.url)` throws "The URL must be of scheme file".
const appCss = readFileSync(resolve(process.cwd(), 'src/app.css'), 'utf8');
const tokensCss = readFileSync(resolve(process.cwd(), 'src/design-tokens.css'), 'utf8');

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
// Vinyl treatment (ticket 26): the class gate reads these at render time.
let isPlaying = false;
let reducedMotionPref = false;
// Destination completeness (ticket 42): volume + playback-boundary readout.
let supportsVolume = true;
// Ticket 57 / slice 20: the destination reads this to decide between a working
// speed chip and **no** control at all — the native engine has no time-stretch,
// and a disabled chip is dead furniture rather than an honest state.
let supportsPlaybackRate = true;
let volume = 0.8;
let nextTrackWarmed = false;
let nextTrackIsWarmed = false;
let crossfadeBlocked = false;

const { mockSeek, mockSetPlaybackRate, mockSetVolume } = vi.hoisted(() => ({
  mockSeek: vi.fn(),
  mockSetPlaybackRate: vi.fn(),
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
        return isPlaying;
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
      get supportsVolume() {
        return supportsVolume;
      },
      get supportsPlaybackRate() {
        return supportsPlaybackRate;
      },
      get volume() {
        return volume;
      },
      get nextTrackWarmed() {
        return nextTrackWarmed;
      },
      get crossfadeBlocked() {
        return crossfadeBlocked;
      },
      get queue() {
        return [];
      },
      get currentIndex() {
        return -1;
      },
      get sleepGainMultiplier() {
        return 1;
      },
      // The flag alone can go stale (a queue edit invalidates the warm
      // entry), so components pair it with this check — see player.svelte.ts.
      isNextTrackWarmed: () => nextTrackIsWarmed,
      setVolume: mockSetVolume,
      seek: mockSeek,
      setPlaybackRate: mockSetPlaybackRate,
      togglePlay: vi.fn(),
      playNext: vi.fn(),
      playPrevious: vi.fn(),
      toggleShuffle: vi.fn(),
      toggleRepeat: vi.fn(),
      clearQueue: vi.fn(),
      playTrackInQueue: vi.fn(),
      removeFromQueue: vi.fn(),
      moveTrack: vi.fn(),
    };
  },
  prefersReducedMotion: () => reducedMotionPref,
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
    isPlaying = false;
    reducedMotionPref = false;
    supportsVolume = true;
    supportsPlaybackRate = true;
    volume = 0.8;
    nextTrackWarmed = false;
    nextTrackIsWarmed = false;
    crossfadeBlocked = false;
    currentTrack = {
      id: 't1',
      title: 'Test Song',
      artist: 'Test Artist',
      cover_art: null,
      starred: null,
    };
    // The destination reads vinyl mode + crossfade at mount; start from the
    // shipped defaults so one test's choice cannot leak into the next.
    localStorage.clear();
  });

  afterEach(() => {
    cleanup();
    localStorage.clear();
  });

  it('renders track info and time display', () => {
    render(FullPlayer, { props: { onClose: vi.fn() } });
    expect(screen.getByText('Test Song')).toBeInTheDocument();
    expect(screen.getByText('Test Artist')).toBeInTheDocument();
    expect(screen.getByText('1:00')).toBeInTheDocument();
    expect(screen.getByText('-4:00')).toBeInTheDocument();
  });

  it('keeps the full track text reachable when the title truncates', () => {
    render(FullPlayer, { props: { onClose: vi.fn() } });
    expect(screen.getByRole('heading', { name: 'Test Song' })).toHaveAttribute(
      'title',
      'Test Song',
    );
    expect(screen.getByText('Test Artist')).toHaveAttribute('title', 'Test Artist');
  });

  it('renders seek bar with slider role', () => {
    render(FullPlayer, { props: { onClose: vi.fn() } });
    expect(screen.getByRole('slider', { name: 'Seek' })).toBeInTheDocument();
  });

  it('fills the seek bar amber, not white — amber = seek progress (DESIGN.md §2)', () => {
    render(FullPlayer, { props: { onClose: vi.fn() } });
    // Scope to the slider: the thumb is amber too, so an unscoped first-match
    // query could pass on the thumb even if the fill had regressed to white.
    const slider = screen.getByRole('slider', { name: 'Seek' });

    const fill = slider.querySelector('div[class*="left-0"]');
    expect(fill).not.toBeNull();
    expect(fill!.className).toContain('top-0'); // the fill, not the buffered range
    expect(fill!.getAttribute('style')).toContain('background: var(--accent)');
    expect(fill!.getAttribute('style')).not.toContain('var(--color-white)');

    const thumb = slider.querySelector('div[class*="top-1/2"]');
    expect(thumb).not.toBeNull();
    expect(thumb!.getAttribute('style')).toContain('background: var(--accent)');
  });

  it('keeps Play as the single amber action and the title in the serif display face', () => {
    render(FullPlayer, { props: { onClose: vi.fn() } });

    const play = screen.getByRole('button', { name: 'Play' });
    // One source of truth for the CTA treatment (architect F2) — the amber
    // triple used to be copy-pasted inline into 11 call sites.
    expect(play.className).toContain('btn-primary');

    // Decision 13 (AA contrast: dark foreground on amber, never white) now
    // lives in `.btn-primary` + its tokens, so assert those declarations.
    const btnPrimary = appCss.match(/\.btn-primary\s*\{[^}]*\}/)?.[0] ?? '';
    expect(btnPrimary).toContain('background: var(--button-primary-bg)');
    expect(btnPrimary).toContain('color: var(--button-primary-text)');
    expect(btnPrimary).not.toMatch(/color:\s*var\(--color-white\)/);
    expect(tokensCss).toContain('--button-primary-bg: var(--accent)');
    expect(tokensCss).toContain('--button-primary-text: var(--color-surface-0)');

    // Decision 7 — no other control in the view wears an amber *fill*
    // (toggle-state tints on shuffle/repeat are icons, not fills).
    const amberFilled = [...document.querySelectorAll('button')].filter((b) =>
      b.classList.contains('btn-primary'),
    );
    expect(amberFilled).toHaveLength(1);

    const title = screen.getByRole('heading', { name: 'Test Song' });
    expect(title.className).toContain('heading-serif');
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

  it('seek slider announces its position as a time, not a percentage', () => {
    render(FullPlayer, { props: { onClose: vi.fn() } });
    const seekBar = screen.getByRole('slider', { name: 'Seek' });
    // aria-valuenow stays a 0-100 number; the human-readable position rides
    // on aria-valuetext, which is what a screen reader reads out.
    expect(seekBar).toHaveAttribute('aria-valuenow', '20');
    expect(seekBar).toHaveAttribute('aria-valuetext', '1:00 of 5:00');
  });

  it('Page keys take the coarse step and Home/End jump to the ends', () => {
    render(FullPlayer, { props: { onClose: vi.fn() } });
    const seekBar = screen.getByRole('slider', { name: 'Seek' });
    seekBar.focus();

    fireEvent.keyDown(seekBar, { key: 'PageUp' });
    expect(mockSeek).toHaveBeenLastCalledWith(70);

    fireEvent.keyDown(seekBar, { key: 'PageDown' });
    expect(mockSeek).toHaveBeenLastCalledWith(50);

    fireEvent.keyDown(seekBar, { key: 'Home' });
    expect(mockSeek).toHaveBeenLastCalledWith(0);

    fireEvent.keyDown(seekBar, { key: 'End' });
    expect(mockSeek).toHaveBeenLastCalledWith(300);
  });

  it('consumes the keys it handles so the page cannot scroll instead', () => {
    render(FullPlayer, { props: { onClose: vi.fn() } });
    const seekBar = screen.getByRole('slider', { name: 'Seek' });
    seekBar.focus();

    const handled = new KeyboardEvent('keydown', {
      key: 'PageDown',
      bubbles: true,
      cancelable: true,
    });
    seekBar.dispatchEvent(handled);
    expect(handled.defaultPrevented).toBe(true);

    const ignored = new KeyboardEvent('keydown', { key: 'k', bubbles: true, cancelable: true });
    seekBar.dispatchEvent(ignored);
    expect(ignored.defaultPrevented).toBe(false);
  });

  it('renders speed button with default 1x', () => {
    render(FullPlayer, { props: { onClose: vi.fn() } });
    expect(screen.getByRole('button', { name: /Playback speed/ })).toHaveTextContent('1x');
  });

  it('calls setPlaybackRate on speed button click', async () => {
    render(FullPlayer, { props: { onClose: vi.fn() } });
    const btn = screen.getByRole('button', { name: /Playback speed/ });
    await fireEvent.click(btn);
    expect(mockSetPlaybackRate).toHaveBeenCalled();
  });

  it('highlights speed button when non-default', () => {
    playbackRate = 1.5;
    render(FullPlayer, { props: { onClose: vi.fn() } });
    const btn = screen.getByRole('button', { name: /Playback speed/ });
    expect(btn).toHaveTextContent('1.5x');
  });

  it('renders no speed control at all on a controller that cannot change rate', async () => {
    // Ticket 57 / slice 20: the native engine has no time-stretch. The honest
    // state is absence — not a disabled 1x chip that reads like a value, takes
    // the transport row's space, and explains itself only via a `title` a touch
    // user can never see. The stored preference must not leak either: it is a
    // preference for a platform that *can* apply it.
    supportsPlaybackRate = false;
    playbackRate = 1.5;
    render(FullPlayer, { props: { onClose: vi.fn() } });

    expect(screen.queryByRole('button', { name: /Playback speed/ })).toBeNull();
    expect(screen.queryByText('1.5x')).toBeNull();
    expect(mockSetPlaybackRate).not.toHaveBeenCalled();
  });

  it('renders a labelled close control on desktop', () => {
    render(FullPlayer, { props: { onClose: vi.fn(), isMobile: false } });
    expect(screen.getByRole('button', { name: 'Close player' })).toBeInTheDocument();
  });

  it('renders a labelled close control on mobile — not Escape-only', () => {
    render(FullPlayer, { props: { onClose: vi.fn(), isMobile: true } });
    expect(screen.getByRole('button', { name: 'Close player' })).toBeInTheDocument();
  });

  it('close button dismisses the dialog', async () => {
    const onClose = vi.fn();
    render(FullPlayer, { props: { onClose, isMobile: true } });
    await fireEvent.click(screen.getByRole('button', { name: 'Close player' }));
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it('still dismisses on Escape', async () => {
    const onClose = vi.fn();
    render(FullPlayer, { props: { onClose, isMobile: true } });
    await fireEvent.keyDown(document, { key: 'Escape' });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it('focuses the close control when mounted so the dialog is immediately dismissable', async () => {
    render(FullPlayer, { props: { onClose: vi.fn(), isMobile: true } });
    await tick();
    expect(screen.getByRole('button', { name: 'Close player' })).toHaveFocus();
  });

  it('exposes a single dialog close affordance with no nested interactive elements', () => {
    render(FullPlayer, { props: { onClose: vi.fn(), isMobile: true } });
    const closeButtons = screen.getAllByRole('button', { name: 'Close player' });
    expect(closeButtons).toHaveLength(1);
    for (const btn of document.querySelectorAll('button')) {
      expect(btn.querySelector('button, a, [role="button"], input, select')).toBeNull();
    }
  });
});

describe('FullPlayer swipe-to-dismiss + scroll lock (ticket 29.2)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    currentTime = 60;
    duration = 300;
    buffered = [];
    playbackRate = 1;
    isPlaying = false;
    reducedMotionPref = false;
    currentTrack = {
      id: 't1',
      title: 'Test Song',
      artist: 'Test Artist',
      cover_art: null,
      starred: null,
    };
    document.body.style.overflow = '';
  });

  afterEach(() => {
    cleanup();
    document.body.style.overflow = '';
  });

  /** Drag down from the header by `dy` px (fires on a header child → bubbles). */
  async function dragFromHeader(dy: number, pointerId = 7) {
    const from = screen.getByRole('button', { name: 'Close player' });
    await fireEvent.pointerDown(from, { pointerId, clientY: 100 });
    await fireEvent.pointerMove(from, { pointerId, clientY: 100 + dy });
    await fireEvent.pointerUp(from, { pointerId, clientY: 100 + dy });
  }

  it('swiping down past the threshold dismisses (mobile)', async () => {
    const onClose = vi.fn();
    render(FullPlayer, { props: { onClose, isMobile: true } });

    await dragFromHeader(150);

    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it('follows the finger while dragging and snaps back below the threshold', async () => {
    const onClose = vi.fn();
    render(FullPlayer, { props: { onClose, isMobile: true } });
    const sheet = screen.getByRole('dialog', { name: 'Full player' });
    const from = screen.getByRole('button', { name: 'Close player' });

    await fireEvent.pointerDown(from, { pointerId: 7, clientY: 100 });
    await fireEvent.pointerMove(from, { pointerId: 7, clientY: 150 });
    await tick(); // flush the swipe-follow style update
    // 50px: tracking (> slop) but under the 96px dismiss threshold.
    expect(sheet.getAttribute('style')).toContain('translateY(50px)');
    expect(sheet.getAttribute('style')).toContain('animation: none');

    await fireEvent.pointerUp(from, { pointerId: 7, clientY: 150 });
    await tick();
    expect(onClose).not.toHaveBeenCalled();
    // Reset: parked at rest, intro animation stays suppressed (no replay).
    expect(sheet.getAttribute('style')).toContain('translateY(0px)');
  });

  it('ignores swipe gestures on desktop', async () => {
    const onClose = vi.fn();
    render(FullPlayer, { props: { onClose, isMobile: false } });

    await dragFromHeader(150);

    expect(onClose).not.toHaveBeenCalled();
  });

  it('ignores drags that originate outside the header (body keeps scrolling)', async () => {
    const onClose = vi.fn();
    render(FullPlayer, { props: { onClose, isMobile: true } });
    const seek = screen.getByRole('slider', { name: 'Seek' });

    await fireEvent.pointerDown(seek, { pointerId: 7, clientY: 100 });
    await fireEvent.pointerMove(seek, { pointerId: 7, clientY: 300 });
    await fireEvent.pointerUp(seek, { pointerId: 7, clientY: 300 });

    expect(onClose).not.toHaveBeenCalled();
  });

  it('locks body scroll while mounted and restores the previous value', async () => {
    document.body.style.overflow = 'scroll';
    const { unmount } = render(FullPlayer, { props: { onClose: vi.fn(), isMobile: true } });
    expect(document.body.style.overflow).toBe('hidden');

    unmount();
    expect(document.body.style.overflow).toBe('scroll');
  });
});

describe('FullPlayer vinyl mode (ticket 26)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    currentTime = 60;
    duration = 300;
    buffered = [];
    playbackRate = 1;
    isPlaying = false;
    reducedMotionPref = false;
    currentTrack = {
      id: 't1',
      title: 'Test Song',
      artist: 'Test Artist',
      cover_art: null,
      starred: null,
    };
    localStorage.clear();
  });

  afterEach(() => {
    cleanup();
    localStorage.clear();
  });

  it('shows the sleeve + record by default (ticket 42: the record is the default view)', () => {
    render(FullPlayer, { props: { onClose: vi.fn() } });

    const stage = document.querySelector('.vinyl-stage');
    expect(stage).not.toBeNull();
    expect(document.querySelector('.vinyl-disc')).not.toBeNull();
    // Paused at rest — no rotation without playback.
    expect(stage!.className).not.toContain('vinyl-spinning');
  });

  it('an explicit opt-out restores the plain artwork view', () => {
    localStorage.setItem('resonance.vinyl_mode', 'false');
    render(FullPlayer, { props: { onClose: vi.fn() } });
    expect(document.querySelector('.vinyl-stage')).toBeNull();
    expect(document.querySelector('.vinyl-disc')).toBeNull();
  });

  it('shows sleeve + record when enabled, paused while nothing plays', () => {
    localStorage.setItem('resonance.vinyl_mode', 'true');
    render(FullPlayer, { props: { onClose: vi.fn() } });

    const stage = document.querySelector('.vinyl-stage');
    expect(stage).not.toBeNull();
    expect(stage!.className).not.toContain('vinyl-spinning');
    // The sleeve holds the artwork (Artwork root div); the record is decoration.
    expect(document.querySelector('.vinyl-sleeve div')).not.toBeNull();
    expect(document.querySelector('.vinyl-disc')).toHaveAttribute('aria-hidden', 'true');
  });

  it('spins only while the track is playing', () => {
    localStorage.setItem('resonance.vinyl_mode', 'true');
    isPlaying = true;
    render(FullPlayer, { props: { onClose: vi.fn() } });

    expect(document.querySelector('.vinyl-stage')!.className).toContain('vinyl-spinning');
  });

  it('carries exactly one §9.2 speed class, defaulting to the shipped value', () => {
    // DESIGN.md §9.2: the disc's speed is one of three named tokens, and the
    // default must be the value that shipped (slow), so enabling the vocabulary
    // does not move the default experience.
    render(FullPlayer, { props: { onClose: vi.fn() } });

    const disc = document.querySelector('.vinyl-disc')!;
    expect(disc.classList.contains('vinyl-spin-slow')).toBe(true);
    expect(disc.classList.contains('vinyl-spin-fast')).toBe(false);
    expect(disc.classList.contains('vinyl-wobble')).toBe(false);
  });

  it('follows the stored record-motion preference, one class only', () => {
    localStorage.setItem('resonance.vinyl_motion', 'wobble');
    render(FullPlayer, { props: { onClose: vi.fn() } });

    const classes = document.querySelector('.vinyl-disc')!.className.split(/\s+/);
    const speeds = classes.filter((c) => c.startsWith('vinyl-spin-') || c === 'vinyl-wobble');
    expect(speeds).toEqual(['vinyl-wobble']);
  });

  it('does not spin while playing when the OS asks for reduced motion', () => {
    localStorage.setItem('resonance.vinyl_mode', 'true');
    isPlaying = true;
    reducedMotionPref = true;
    render(FullPlayer, { props: { onClose: vi.fn() } });

    const stage = document.querySelector('.vinyl-stage');
    expect(stage).not.toBeNull();
    expect(stage!.className).not.toContain('vinyl-spinning');
  });

  it('Simplified keeps the record and drops the motion (ticket 42)', () => {
    localStorage.setItem('resonance.vinyl_mode', 'simplified');
    // Playing, OS allows motion — and it still holds still: that is the
    // whole point of the middle state.
    isPlaying = true;
    render(FullPlayer, { props: { onClose: vi.fn() } });

    const stage = document.querySelector('.vinyl-stage');
    expect(stage).not.toBeNull();
    expect(document.querySelector('.vinyl-disc')).not.toBeNull();
    expect(stage!.className).not.toContain('vinyl-spinning');
  });

  it('Off shows plain artwork with no record at all (ticket 42)', () => {
    localStorage.setItem('resonance.vinyl_mode', 'off');
    isPlaying = true;
    render(FullPlayer, { props: { onClose: vi.fn() } });

    expect(document.querySelector('.vinyl-stage')).toBeNull();
    expect(document.querySelector('.vinyl-disc')).toBeNull();
  });

  it('ships the stylesheet: paused by default, running under the class, cut for reduced motion', () => {
    // The class gate is JS; these are the CSS lines of defense. Slice 20 moved
    // the pause into the speed class's `animation` shorthand — the shorthand
    // resets `animation-play-state`, so a separate pause rule on `.vinyl-disc`
    // would be silently overridden by whichever variant landed. The contract is
    // therefore: the disc declares no animation at rest, each variant pauses
    // itself, and `.vinyl-spinning` (higher specificity) is the only starter.
    const discBlock = appCss.match(/\.vinyl-disc\s*\{[^}]*\}/)?.[0] ?? '';
    expect(discBlock).not.toMatch(/animation\s*:/);
    expect(appCss).toContain('@keyframes vinyl-spin');
    expect(appCss).toContain('@keyframes vinyl-wobble');

    // Each of the three §9.2 variants carries the full shorthand *and* its pause.
    for (const variant of ['.vinyl-spin-slow', '.vinyl-spin-fast', '.vinyl-wobble']) {
      const block =
        appCss.match(new RegExp(`${variant.replace('.', '\\.')}\\s*\\{[^}]*\\}`))?.[0] ?? '';
      expect(block, variant).toMatch(/animation:[^;]*paused;/);
    }

    const running = appCss.match(/\.vinyl-spinning \.vinyl-disc\s*\{[^}]*\}/)?.[0] ?? '';
    expect(running).toContain('animation-play-state: running');

    // Everything after the vinyl block — keyframes then the media rule, which
    // must come last because it ties on specificity with the variants.
    const fromVinyl = appCss.slice(appCss.indexOf('.vinyl-wobble'));
    const reducedCut = fromVinyl.match(
      /@media \(prefers-reduced-motion: reduce\)\s*\{[^}]*\.vinyl-disc\s*\{[^}]*\}/,
    )?.[0];
    expect(reducedCut).toBeTruthy();
    expect(reducedCut).toContain('animation: none');
  });
});

/**
 * Ticket 42 — brief §7: the destination must carry volume and state the
 * playback-boundary conditions it would otherwise run silently.
 */
describe('FullPlayer destination completeness (ticket 42)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    currentTime = 60;
    duration = 300;
    buffered = [];
    playbackRate = 1;
    isPlaying = false;
    reducedMotionPref = false;
    supportsVolume = true;
    supportsPlaybackRate = true;
    volume = 0.8;
    nextTrackWarmed = false;
    nextTrackIsWarmed = false;
    crossfadeBlocked = false;
    currentTrack = {
      id: 't1',
      title: 'Test Song',
      artist: 'Test Artist',
      cover_art: null,
      starred: null,
    };
    localStorage.clear();
  });

  afterEach(() => {
    cleanup();
    localStorage.clear();
  });

  it('carries a volume slider, not only the mini dock does', () => {
    render(FullPlayer, { props: { onClose: vi.fn() } });

    const slider = screen.getByRole('slider', { name: 'Volume' });
    expect(slider).toBeEnabled();
    expect(slider).toHaveValue('0.8');
    expect(slider).not.toHaveAttribute('aria-describedby');
  });

  it('its volume slider drives the shared store', async () => {
    render(FullPlayer, { props: { onClose: vi.fn() } });

    const slider = screen.getByRole('slider', { name: 'Volume' });
    await fireEvent.input(slider, { target: { value: '0.5' } });

    expect(mockSetVolume).toHaveBeenCalledWith(0.5);
  });

  it('is honest when the device has no volume control — disabled and explained', () => {
    supportsVolume = false;
    render(FullPlayer, { props: { onClose: vi.fn() } });

    const slider = screen.getByRole('slider', { name: 'Volume' });
    expect(slider).toBeDisabled();
    // Prefixed per mount: the dock and this route are in the DOM together.
    expect(slider).toHaveAttribute('aria-describedby', 'full-volume-unavailable-note');
    expect(document.getElementById('full-volume-unavailable-note')?.textContent).toMatch(
      /Volume isn't available/,
    );
  });

  it('renders two-column Stillness Mode with Lyrics and Up Next tabs on desktop', async () => {
    render(FullPlayer, { props: { onClose: vi.fn(), isMobile: false } });

    const companion = screen.getByRole('region', { name: 'Stillness companion' });
    expect(companion).toBeInTheDocument();

    const lyricsTab = screen.getByRole('tab', { name: 'Lyrics' });
    const queueTab = screen.getByRole('tab', { name: 'Up Next' });
    expect(lyricsTab).toHaveAttribute('aria-selected', 'true');
    expect(queueTab).toHaveAttribute('aria-selected', 'false');

    await fireEvent.click(queueTab);
    expect(queueTab).toHaveAttribute('aria-selected', 'true');
    expect(lyricsTab).toHaveAttribute('aria-selected', 'false');
    expect(screen.queryByRole('group', { name: 'Playback transitions' })).not.toBeInTheDocument();
  });

  it('exposes Acoustic Comfort and Sleep Timer dialogs from desktop header controls', async () => {
    render(FullPlayer, { props: { onClose: vi.fn(), isMobile: false } });

    await fireEvent.click(screen.getByRole('button', { name: 'Acoustic Comfort' }));
    expect(screen.getByRole('dialog', { name: 'Acoustic Comfort' })).toBeInTheDocument();

    await fireEvent.click(screen.getByRole('button', { name: 'Sleep Timer' }));
    expect(screen.queryByRole('dialog', { name: 'Acoustic Comfort' })).not.toBeInTheDocument();
    expect(screen.getByRole('dialog', { name: 'Sleep Timer' })).toBeInTheDocument();
  });

  it('keeps single-column mobile layout with sheet toggles and acoustic/sleep controls', () => {
    render(FullPlayer, { props: { onClose: vi.fn(), isMobile: true } });

    expect(screen.queryByRole('region', { name: 'Stillness companion' })).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Show queue' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Acoustic Comfort' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Sleep Timer' })).toBeInTheDocument();
  });

  it('opens the Signal Path inspection dialog from FullPlayer', async () => {
    render(FullPlayer, { props: { onClose: vi.fn(), isMobile: false } });

    await fireEvent.click(screen.getByRole('button', { name: 'Inspect audio signal path' }));
    expect(screen.getByRole('dialog', { name: 'Audio signal path' })).toBeInTheDocument();
    expect(screen.getByText('Source')).toBeInTheDocument();
    expect(screen.getByText('Processing')).toBeInTheDocument();
    expect(screen.getByText('Output')).toBeInTheDocument();
  });
});
