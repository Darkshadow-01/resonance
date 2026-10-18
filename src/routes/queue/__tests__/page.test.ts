// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, cleanup, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { tick } from 'svelte';

vi.mock('$lib/components/Player/QueueList.svelte', async () => ({
  default: (await import('./QueueListStub.svelte')).default,
}));
vi.mock('$lib/components/Player/QueueHeader.svelte', async () => ({
  default: (await import('./QueueHeaderStub.svelte')).default,
}));
vi.mock('$lib/components/CommandPalette/CommandPalette.svelte', async () => ({
  default: (await import('../../now-playing/__tests__/CommandPaletteStub.svelte')).default,
}));

import QueuePage from '../+page.svelte';

beforeEach(() => {
  vi.clearAllMocks();
});

afterEach(() => {
  cleanup();
  // Drop the length override so the next test sees jsdom's real history.
  Reflect.deleteProperty(window.history, 'length');
});

describe('/queue route (ticket 25)', () => {
  it('renders the shared queue list under a titled header, scroll-pinned to the viewport', async () => {
    render(QueuePage);
    await tick();

    expect(screen.getByRole('heading', { name: 'Queue' })).toBeInTheDocument();
    // Item 8: the page composes the shared list + controls under its own title
    // bar — it is not the sheet, so there is no "Up Next" heading here.
    expect(screen.queryByText('Up Next')).toBeNull();
    const list = screen.getByTestId('queue-list');
    // The page column owns a fixed height so the list — not the page —
    // scrolls on small viewports.
    const column = list.parentElement!;
    expect(column.className).toContain('min-h-0');
    expect(column.className).toContain('flex-1');
    expect(screen.getByTestId('queue-header')).toBeInTheDocument();
    expect(screen.getByTestId('palette-host')).toBeInTheDocument();
  });

  it('the back link pops history like every other page (falls back to href)', async () => {
    Object.defineProperty(window.history, 'length', { value: 3, configurable: true });
    const back = vi.spyOn(window.history, 'back').mockImplementation(() => {});
    render(QueuePage);

    await userEvent.click(screen.getByRole('link', { name: 'Back to home' }));

    expect(back).toHaveBeenCalledTimes(1);
    back.mockRestore();
  });

  it('the back link keeps a real href for no-history (deep link) fallbacks', async () => {
    render(QueuePage);

    const link = screen.getByRole('link', { name: 'Back to home' });
    expect(link).toHaveAttribute('href', '/');
  });
});
