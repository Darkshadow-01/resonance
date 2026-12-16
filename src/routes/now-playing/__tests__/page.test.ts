// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, cleanup, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { tick } from 'svelte';

const { mockCloseNowPlaying, mockRestorePlayerFocus } = vi.hoisted(() => ({
  mockCloseNowPlaying: vi.fn(),
  mockRestorePlayerFocus: vi.fn(),
}));

// Route wiring only: full_player's own behaviour is unit-tested separately.
vi.mock('$lib/navigation/full_player', () => ({
  closeNowPlaying: mockCloseNowPlaying,
  restorePlayerFocus: mockRestorePlayerFocus,
}));
vi.mock('$lib/components/Player/FullPlayer.svelte', async () => ({
  default: (await import('./FullPlayerStub.svelte')).default,
}));
vi.mock('$lib/components/CommandPalette/CommandPalette.svelte', async () => ({
  default: (await import('./CommandPaletteStub.svelte')).default,
}));

import NowPlayingPage from '../+page.svelte';

beforeEach(() => {
  vi.clearAllMocks();
});

afterEach(() => cleanup());

describe('/now-playing route (ticket 25)', () => {
  it('mounts the full player dialog and the palette host', async () => {
    render(NowPlayingPage);
    await tick();

    expect(screen.getByRole('dialog', { name: 'Full player' })).toBeInTheDocument();
    expect(screen.getByTestId('palette-host')).toBeInTheDocument();
    expect(screen.getByTestId('mobile-flag')).toHaveTextContent('false');
  });

  it('wires the in-player close path (button/Escape/swipe) to closeNowPlaying', async () => {
    render(NowPlayingPage);
    await tick();

    await userEvent.click(screen.getByRole('button', { name: 'Close stub' }));

    expect(mockCloseNowPlaying).toHaveBeenCalledTimes(1);
  });

  it('restores focus to the opener whenever the route unmounts (system Back too)', async () => {
    const { unmount } = render(NowPlayingPage);
    await tick();
    expect(mockRestorePlayerFocus).not.toHaveBeenCalled();

    unmount(); // any unmount path: Back, Escape, swipe, navigating away

    expect(mockRestorePlayerFocus).toHaveBeenCalledTimes(1);
  });
});
