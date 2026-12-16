import { describe, it, expect } from 'vitest';
import {
  isNavItemActive,
  MOBILE_BOTTOM_NAV_ITEMS,
  PRIMARY_NAV_ITEMS,
  SECONDARY_NAV_ITEMS,
  TOP_BAR_NAV_ITEMS,
} from '../routes';

describe('navigation route matching', () => {
  it('matches desktop primary, tabbed, and detail routes accurately', () => {
    expect(isNavItemActive('/', new URL('https://app.local/'))).toBe(true);
    expect(isNavItemActive('/', new URL('https://app.local/?tab=discover'))).toBe(true);
    expect(isNavItemActive('/', new URL('https://app.local/?tab=albums'))).toBe(false);

    expect(isNavItemActive('/?tab=albums', new URL('https://app.local/?tab=albums'))).toBe(true);
    expect(isNavItemActive('/?tab=albums', new URL('https://app.local/album/al-1'))).toBe(true);
    expect(isNavItemActive('/?tab=artists', new URL('https://app.local/artist/ar-1'))).toBe(true);
    expect(isNavItemActive('/?tab=starred', new URL('https://app.local/?tab=starred'))).toBe(true);

    expect(isNavItemActive('/playlists', new URL('https://app.local/playlists'))).toBe(true);
    expect(isNavItemActive('/playlists', new URL('https://app.local/playlist/pl-1'))).toBe(true);
    expect(isNavItemActive('/settings', new URL('https://app.local/settings'))).toBe(true);
  });

  it('matches bottom navigation library umbrellas across nested routes and tabs', () => {
    expect(isNavItemActive('/', new URL('https://app.local/'), 'bottom')).toBe(true);
    expect(isNavItemActive('/', new URL('https://app.local/?tab=albums'), 'bottom')).toBe(false);
    expect(isNavItemActive('/library', new URL('https://app.local/?tab=albums'), 'bottom')).toBe(
      true,
    );
    expect(isNavItemActive('/library', new URL('https://app.local/album/al-9'), 'bottom')).toBe(
      true,
    );
    expect(isNavItemActive('/library', new URL('https://app.local/playlist/pl-2'), 'bottom')).toBe(
      true,
    );
    expect(isNavItemActive('/downloads', new URL('https://app.local/downloads'), 'bottom')).toBe(
      true,
    );
  });

  it('exposes consistent item lists across desktop, topbar, and mobile navs', () => {
    expect(PRIMARY_NAV_ITEMS.length).toBeGreaterThanOrEqual(5);
    expect(SECONDARY_NAV_ITEMS.length).toBeGreaterThanOrEqual(5);
    expect(TOP_BAR_NAV_ITEMS.map((i) => i.href)).toContain('/playlists');
    expect(MOBILE_BOTTOM_NAV_ITEMS.map((i) => i.href)).toEqual([
      '/',
      '/search',
      '/library',
      '/downloads',
      '/queue',
    ]);
  });
});
