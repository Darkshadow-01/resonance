// @vitest-environment jsdom
import { describe, it, expect, afterEach, vi } from 'vitest';
import { render, cleanup } from '@testing-library/svelte';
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

describe('BottomNav (floating pill)', () => {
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
    expect(style).toContain('env(safe-area-inset-bottom, 0px)');
    expect(style).toContain('env(safe-area-inset-left, 0px)');
    expect(style).toContain('env(safe-area-inset-right, 0px)');
    expect(style).toContain('box-shadow: var(--shadow-lg)');
    expect(style).toContain('background: var(--bg-surface)');
    // No glassmorphism on the dock (DESIGN.md §7).
    expect(style).not.toContain('backdrop-filter');
  });

  it('renders five destinations with the home item active on /', () => {
    route.pathname = '/';
    const { container } = render(BottomNav);
    const links = container.querySelectorAll('nav a');

    expect(links).toHaveLength(5);
    expect([...links].map((a) => a.getAttribute('href'))).toEqual([
      '/',
      '/search',
      '/genres',
      '/playlists',
      '/downloads',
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
});
