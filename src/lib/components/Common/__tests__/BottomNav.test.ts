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

describe('BottomNav (mobile tab bar)', () => {
  beforeEach(() => {
    authMock.isInsecureConnection = false;
    authMock.logout.mockResolvedValue(undefined);
    gotoMock.mockResolvedValue(undefined);
  });

  afterEach(() => cleanup());

  it('renders a floating Liquid Glass capsule dock paired with a detached Search pill and safe-area reserve', () => {
    const { container } = render(BottomNav);
    const nav = container.querySelector('nav')!;
    const capsule = nav.querySelector('div.glass-liquid-pill')!;
    const searchLink = container.querySelector('nav a[href="/search"]')!;

    expect(nav).toHaveAttribute('aria-label', 'Bottom navigation');
    expect(nav.className).toContain('left-3');
    expect(nav.className).toContain('right-3');
    expect(nav.className).toContain('bottom-[calc(0.5rem+env(safe-area-inset-bottom,0))]');
    expect(capsule).not.toBeNull();
    expect(capsule.className).toContain('rounded-full');
    expect(capsule.className).toContain('glass');
    expect(searchLink.className).toContain('glass-liquid-circle');
    expect(searchLink.className).toContain('rounded-full');
  });

  it('renders five core mobile destinations (Home, Library, Downloads, Queue, detached Search)', () => {
    route.pathname = '/';
    const { container } = render(BottomNav);
    const links = container.querySelectorAll('nav a');

    expect(links).toHaveLength(5);
    expect([...links].map((a) => a.getAttribute('href'))).toEqual([
      '/',
      '/library',
      '/downloads',
      '/queue',
      '/search',
    ]);
    expect(links[0]).toHaveAttribute('aria-current', 'page');
    expect(links[0]!.className).toContain('glass-liquid-active');
    expect(links[0]!.className).toContain('text-[var(--accent)]');
    for (const link of links) {
      expect(link).toHaveAccessibleName();
    }
  });

  it('activates the matching destination by route prefix including the detached Search pill', () => {
    route.pathname = '/search';
    const { container } = render(BottomNav);
    const links = container.querySelectorAll('nav a');

    expect(links[0]).not.toHaveAttribute('aria-current');
    expect(links[4]).toHaveAttribute('aria-current', 'page');
    expect(links[4]!.className).toContain('glass-liquid-active');
    expect(links[4]!.className).toContain('text-[var(--accent)]');
  });

  it('marks Library active instead of Home on /?tab=albums, artists, and starred', () => {
    for (const tab of ['albums', 'artists', 'starred']) {
      route.pathname = `/?tab=${tab}`;
      const { container } = render(BottomNav);
      const links = container.querySelectorAll('nav a');
      expect(links[0]).not.toHaveAttribute('aria-current');
      expect(links[1]).toHaveAttribute('aria-current', 'page');
      cleanup();
    }
  });

  it('renders no HTTP indicator when the connection is secure', () => {
    authMock.isInsecureConnection = false;
    const { container } = render(BottomNav);

    expect(container.querySelector('button')).toBeNull();
    expect(container.querySelector('[role="status"]')!.textContent).toBe('');
    expect(container.querySelectorAll('nav a')).toHaveLength(5);
  });

  it('shows the persistent HTTP chip above the bar when the connection is insecure', async () => {
    authMock.isInsecureConnection = true;
    const { container } = render(BottomNav);

    const chip = container.querySelector('nav button')!;
    expect(chip).not.toBeNull();
    expect(chip).toHaveAccessibleName(/HTTP/i);
    expect(chip).toHaveAccessibleName(/not encrypted/i);
    expect(chip).toHaveAttribute('title', expect.stringMatching(/not encrypted \(HTTP\)/i));
    expect(chip.getAttribute('style')).toContain('var(--accent-muted)');
    expect(container.querySelector('[role="status"]')).toHaveTextContent(/not encrypted \(HTTP\)/i);
    expect(chip.parentElement!.className).toContain('absolute');
    expect(container.querySelectorAll('nav a')).toHaveLength(5);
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
