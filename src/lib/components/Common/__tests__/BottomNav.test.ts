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

describe('BottomNav (floating pill)', () => {
  beforeEach(() => {
    authMock.isInsecureConnection = false;
    authMock.logout.mockResolvedValue(undefined);
    gotoMock.mockResolvedValue(undefined);
  });

  afterEach(() => cleanup());

  it('renders a pill dock inset from the screen edges, with safe-area reserve', () => {
    const { container } = render(BottomNav);
    const nav = container.querySelector('nav')!;
    const style = nav.getAttribute('style')!;

    expect(nav).toHaveAttribute('aria-label', 'Bottom navigation');
    expect(nav.className).toContain('rounded-full');
    expect(nav.className).toContain('left-3');
    expect(nav.className).toContain('right-3');
    // Class-level fallback for the inline `calc()` — if a WebView can't parse
    // `env()` the inline declaration drops and the dock still sits at 12px.
    expect(nav.className).toContain('bottom-3');
    expect(style).toContain('env(safe-area-inset-bottom, 0)');
    expect(style).toContain('env(safe-area-inset-left, 0)');
    expect(style).toContain('env(safe-area-inset-right, 0)');
    expect(style).toContain('box-shadow: var(--shadow-lg)');
    // Glass since ADR-0008's addendum: the dock is `fixed` over the shell's
    // scroller, so content genuinely passes beneath it — the *property* the
    // allow-list now names, and the reason it is admissible where the desktop
    // sidebar is not (measured 0px² of overlap: nothing is painted under it).
    expect(nav.className).toContain('glass');
    // The fill is deliberately NOT inline: an inline `background` would beat the
    // material's and leave the blur invisible behind an opaque pill.
    expect(nav.style.background).toBe('');
    expect(style).not.toContain('backdrop-filter');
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
    expect(links[0]!.className).toContain('rounded-full');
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
    expect(links[1]!.getAttribute('style')).toContain('var(--accent-muted)');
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
