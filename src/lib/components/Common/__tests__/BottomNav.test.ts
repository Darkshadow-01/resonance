// @vitest-environment jsdom
import { describe, it, expect, afterEach, beforeEach, vi } from 'vitest';
import { render, cleanup, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import BottomNav from '../BottomNav.svelte';

// $app/stores is provided by the SvelteKit runtime; pin the current route so
// the active-item assertions are deterministic.
const route = vi.hoisted(() => ({ pathname: '/' }));
vi.mock('$app/stores', () => ({
  page: {
    subscribe(run: (value: { url: URL }) => void) {
      run({ url: new URL(`http://localhost${route.pathname}`) });
      return () => {};
    },
  },
}));

const { authMock, gotoMock } = vi.hoisted(() => ({
  authMock: {
    isInsecureConnection: false,
    logout: vi.fn(),
  },
  gotoMock: vi.fn(),
}));
vi.mock('$lib/stores/auth.svelte', () => ({ auth: authMock }));
vi.mock('$app/navigation', () => ({ goto: gotoMock }));

describe('BottomNav (doc tab bar)', () => {
  beforeEach(() => {
    authMock.isInsecureConnection = false;
    authMock.logout.mockResolvedValue(undefined);
    gotoMock.mockResolvedValue(undefined);
  });

  afterEach(() => cleanup());

  // STALE (repaired): the floating pill dock (decision 11) was replaced by the
  // design doc's full-width text tab bar (design/resonance-design-system.figcraft,
  // "Mobile 01 · Home") — flat bar, hairline top border, amber active tab. The
  // safe-area reserve survives as `padding-bottom: env()` so the labels clear
  // the Android gesture bar while the bar's background extends under it.
  it('renders a full-width text tab bar with a safe-area reserve', () => {
    const { container } = render(BottomNav);
    const nav = container.querySelector('nav')!;

    expect(nav).toHaveAttribute('aria-label', 'Bottom navigation');
    expect(nav.className).toContain('left-0');
    expect(nav.className).toContain('right-0');
    expect(nav.className).toContain('bottom-0');
    // Flat bar: opaque fill, hairline top border — no glass, no pill. The
    // safe-area reserve is a class-level arbitrary value, so a WebView that
    // can't parse `env()` simply drops the padding (the bar sits at the very
    // bottom edge — the pre-edge-to-edge look).
    expect(nav.className).toContain('bg-[var(--color-surface-1)]');
    expect(nav.className).toContain('border-t');
    expect(nav.className).toContain('pb-[env(safe-area-inset-bottom,0)]');
    expect(nav.className).not.toContain('rounded-full');
    expect(nav.className).not.toContain('glass');
  });

  it('renders six destinations (settings included) with home active on /', () => {
    route.pathname = '/';
    const { container } = render(BottomNav);
    const links = container.querySelectorAll('nav a');

    expect(links).toHaveLength(6);
    expect([...links].map((a) => a.getAttribute('href'))).toEqual([
      '/',
      '/search',
      '/genres',
      '/playlists',
      '/downloads',
      '/settings',
    ]);
    expect(links[0]).toHaveAttribute('aria-current', 'page');
    // The doc's active treatment: a bright label plus a small amber tick
    // above it. The label colour is a state signal; the tick is the brand.
    expect(links[0]!.className).toContain('var(--text-primary)');
    expect(links[0]!.querySelector('span[aria-hidden]')?.getAttribute('style')).toContain(
      'var(--accent)',
    );
    for (const link of links) {
      expect(link).toHaveAccessibleName();
    }
  });

  it('activates the matching destination by route prefix', () => {
    route.pathname = '/search';
    const { container } = render(BottomNav);
    const links = container.querySelectorAll('nav a');

    expect(links[0]).not.toHaveAttribute('aria-current');
    expect(links[1]).toHaveAttribute('aria-current', 'page');
    expect(links[1]!.className).toContain('var(--text-primary)');
    expect(links[1]!.querySelector('span[aria-hidden]')?.getAttribute('style')).toContain(
      'var(--accent)',
    );
  });

  it('renders no HTTP indicator when the connection is secure', () => {
    authMock.isInsecureConnection = false;
    const { container } = render(BottomNav);

    expect(container.querySelector('button')).toBeNull();
    // Only the empty (sr-only) live region remains — no visual change.
    expect(container.querySelector('[role="status"]')!.textContent).toBe('');
    expect(container.querySelectorAll('nav a')).toHaveLength(6);
  });

  it('shows the persistent HTTP chip above the pill when the connection is insecure', async () => {
    authMock.isInsecureConnection = true;
    const { container } = render(BottomNav);

    const chip = container.querySelector('nav button')!;
    expect(chip).not.toBeNull();
    expect(chip).toHaveAccessibleName(/HTTP/i);
    expect(chip).toHaveAccessibleName(/not encrypted/i);
    expect(chip).toHaveAttribute('title', expect.stringMatching(/not encrypted \(HTTP\)/i));
    expect(chip.getAttribute('style')).toContain('var(--accent-muted)');
    // Visible at rest, announced politely.
    expect(container.querySelector('[role="status"]')).toHaveTextContent(/not encrypted \(HTTP\)/i);
    // Out of flow: the six destinations never shift.
    expect(chip.parentElement!.className).toContain('absolute');
    expect(container.querySelectorAll('nav a')).toHaveLength(6);
  });

  it('the chip opens the explanation with a reconnect-over-HTTPS action', async () => {
    const user = userEvent.setup();
    authMock.isInsecureConnection = true;
    const { container } = render(BottomNav);

    await user.click(container.querySelector('nav button')!);

    const panel = screen.getByRole('group', { name: /Connection not encrypted/i });
    expect(panel).toHaveTextContent(/not encrypted \(HTTP\)/i);

    await user.click(screen.getByRole('button', { name: /reconnect with HTTPS/i }));
    expect(authMock.logout).toHaveBeenCalledTimes(1);
    expect(gotoMock).toHaveBeenCalledWith('/login');
  });
});
