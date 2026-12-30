export interface NavItem {
  readonly href: string;
  readonly label: string;
}

export const PRIMARY_NAV_ITEMS: readonly NavItem[] = [
  { href: '/', label: 'Home' },
  { href: '/search', label: 'Search' },
  { href: '/shelf', label: 'Shelf' },
  { href: '/library', label: 'Library' },
  { href: '/?tab=albums', label: 'Albums' },
  { href: '/?tab=artists', label: 'Artists' },
  { href: '/genres', label: 'Browse' },
];

export const SECONDARY_NAV_ITEMS: readonly NavItem[] = [
  { href: '/?tab=starred', label: 'Favorites' },
  { href: '/playlists', label: 'Playlists' },
  { href: '/folders', label: 'Folders' },
  { href: '/downloads', label: 'Downloads' },
  { href: '/queue', label: 'Queue' },
];

export const TOP_BAR_NAV_ITEMS: readonly NavItem[] = [
  { href: '/', label: 'Home' },
  { href: '/shelf', label: 'Shelf' },
  { href: '/library', label: 'Library' },
  { href: '/?tab=albums', label: 'Albums' },
  { href: '/?tab=artists', label: 'Artists' },
  { href: '/?tab=starred', label: 'Favorites' },
  { href: '/genres', label: 'Browse' },
  { href: '/playlists', label: 'Playlists' },
  { href: '/downloads', label: 'Downloads' },
  { href: '/queue', label: 'Queue' },
];

export const MOBILE_BOTTOM_NAV_ITEMS: readonly NavItem[] = [
  { href: '/', label: 'Home' },
  { href: '/search', label: 'Search' },
  { href: '/library', label: 'Library' },
  { href: '/downloads', label: 'Downloads' },
  { href: '/queue', label: 'Queue' },
];

const BOTTOM_LIBRARY_TABS = new Set(['albums', 'artists', 'starred']);
const BOTTOM_LIBRARY_PREFIXES = [
  '/library',
  '/playlists',
  '/playlist/',
  '/folders',
  '/genres',
  '/album/',
  '/artist/',
];

export function isNavItemActive(
  href: string,
  url: URL,
  mode: 'desktop' | 'bottom' = 'desktop',
): boolean {
  const pathname = url.pathname;
  const currentTab = url.searchParams.get('tab');

  if (mode === 'bottom') {
    if (href === '/') {
      return pathname === '/' && (!currentTab || !BOTTOM_LIBRARY_TABS.has(currentTab));
    }
    if (href === '/library') {
      return (
        BOTTOM_LIBRARY_PREFIXES.some((prefix) => pathname.startsWith(prefix)) ||
        (pathname === '/' && Boolean(currentTab && BOTTOM_LIBRARY_TABS.has(currentTab)))
      );
    }
    return pathname.startsWith(href);
  }

  if (href === '/') {
    return pathname === '/' && (!currentTab || currentTab === 'discover');
  }
  const qIdx = href.indexOf('?tab=');
  if (qIdx >= 0) {
    const targetTab = href.slice(qIdx + 5);
    if (pathname === '/' && currentTab === targetTab) return true;
    if (targetTab === 'albums' && pathname.startsWith('/album/')) return true;
    if (targetTab === 'artists' && pathname.startsWith('/artist/')) return true;
    return false;
  }
  if (href === '/playlists') {
    return pathname.startsWith('/playlists') || pathname.startsWith('/playlist/');
  }
  return pathname.startsWith(href);
}
