<script lang="ts">
  import { page } from '$app/stores';
  import { Home, Search, ListMusic, CloudDownload, Tag } from '@lucide/svelte';

  const navItems = [
    { href: '/', label: 'Home', icon: Home },
    { href: '/search', label: 'Search', icon: Search },
    { href: '/genres', label: 'Browse', icon: Tag },
    { href: '/playlists', label: 'Playlists', icon: ListMusic },
    { href: '/downloads', label: 'Downloads', icon: CloudDownload },
  ];

  function isActive(href: string, pathname: string) {
    if (href === '/') return pathname === '/';
    return pathname.startsWith(href);
  }
</script>

<!--
  Floating pill dock (decision 11, confirmed 2026-09-27): inset 12px from the
  screen edges instead of a full-bleed bar — the pattern seen on four of the
  ten reference sites. Surface-1 fill + hairline + soft --shadow-lg keeps it
  legible over scrolled content without glassmorphism. Height ≈66px including
  borders; callers reserve space via `main` padding and NowPlaying's `bottom`.
  Each offset is `calc(<base> + env(<inset>, 0px))`: `viewport-fit=cover`
  (app.html) makes the insets non-zero under Android 15 edge-to-edge, the
  `env()` fallback keeps the declaration valid on WebViews without it, and the
  `left-3 right-3 bottom-3` classes are the last-resort value if `env()` is
  unsupported outright (an unparsable inline declaration drops the whole
  property, which would otherwise leave the dock with no offset at all).
-->
<nav
  class="fixed left-3 right-3 bottom-3 z-40 flex items-center rounded-full px-1.5 py-1.5"
  style="bottom: calc(0.75rem + env(safe-area-inset-bottom, 0px)); left: calc(0.75rem + env(safe-area-inset-left, 0px)); right: calc(0.75rem + env(safe-area-inset-right, 0px)); background: var(--bg-surface); border: 1px solid var(--border); box-shadow: var(--shadow-lg);"
  aria-label="Bottom navigation"
>
  {#each navItems as item (item.href)}
    {@const active = isActive(item.href, $page.url.pathname)}
    <a
      href={item.href}
      aria-current={active ? 'page' : undefined}
      class="relative flex min-w-[56px] flex-1 flex-col items-center gap-0.5 rounded-full px-1 py-2 transition-colors duration-150 no-underline btn-tactile"
      style={active
        ? 'background: var(--accent-muted); color: var(--color-amber-400);'
        : 'color: var(--text-tertiary);'}
    >
      <item.icon size={21} strokeWidth={active ? 2.2 : 1.7} />
      <!-- nowrap: "Downloads" is ~50px at 11px and the cell floor is ~48px —
           it wrapped to two lines at ≤320px viewports. -->
      <span class="text-2xs font-medium whitespace-nowrap">{item.label}</span>
    </a>
  {/each}
</nav>
