// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, fireEvent } from '@testing-library/svelte';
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
