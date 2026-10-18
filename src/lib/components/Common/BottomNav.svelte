<script lang="ts">
  import { page } from '$app/stores';
  import { Home, Search, ListMusic, CloudDownload, Tag, Settings } from '@lucide/svelte';
  import InsecureHttpWarning from '$lib/components/Common/InsecureHttpWarning.svelte';

  const navItems = [
    { href: '/', label: 'Home', icon: Home },
    { href: '/search', label: 'Search', icon: Search },
    { href: '/genres', label: 'Browse', icon: Tag },
    { href: '/playlists', label: 'Playlists', icon: ListMusic },
    { href: '/downloads', label: 'Downloads', icon: CloudDownload },
    // Settings is a first-class mobile destination (ticket 29.3) — it lives
    // in the dock instead of only in the desktop sidebar.
    { href: '/settings', label: 'Settings', icon: Settings },
  ];

  function isActive(href: string, pathname: string) {
    if (href === '/') return pathname === '/';
    return pathname.startsWith(href);
  }
</script>

<!--
  Floating pill dock (decision 11, confirmed 2026-09-27): inset 12px from the
  screen edges instead of a full-bleed bar — the pattern seen on four of the
  ten reference sites. Height ≈66px including borders; callers reserve space via
  `main` padding and NowPlaying's `bottom`.

  Glass (ADR-0008 addendum, 2026-10-18): the dock is `fixed` over the shell's
  scroller, so content genuinely passes beneath it — which is exactly the
  property the amended allow-list names, and the reason it is admissible where
  the desktop sidebar is not (measured: 0px² of overlap, nothing painted
  underneath). The envelope is untouched — the bar probe put the shipped 20px at
  "p50 unchanged, p95 18.3 → 26.3ms" and 30–40px at not reliably affordable on a
  bar, so nothing here reaches for a larger radius. The opaque fallback is the
  same colour this dock wore before the tier (`--player-bg` and `--bg-surface`
  are both `--color-surface-1`), so an engine without `backdrop-filter`, or a
  reader who asked for less transparency, gets the pre-tier look exactly rather
  than a near-miss. The fill is deliberately **not** inline: an inline
  `background` would beat the material's and make the blur invisible behind an
  opaque pill.

  Each offset is `calc(<base> + env(<inset>, 0))`: `viewport-fit=cover`
  (app.html) makes the insets non-zero under Android 15 edge-to-edge, the
  `env()` fallback keeps the declaration valid on WebViews without it, and the
  `left-3 right-3 bottom-3` classes are the last-resort value if `env()` is
  unsupported outright (an unparsable inline declaration drops the whole
  property, which would otherwise leave the dock with no offset at all).
-->
<nav
  class="glass fixed left-3 right-3 bottom-3 z-40 flex items-center rounded-full px-1.5 py-1.5"
  style="bottom: calc(0.75rem + env(safe-area-inset-bottom, 0)); left: calc(0.75rem + env(safe-area-inset-left, 0)); right: calc(0.75rem + env(safe-area-inset-right, 0)); border: var(--border-w) solid var(--border); box-shadow: var(--shadow-lg);"
  aria-label="Bottom navigation"
>
  {#each navItems as item (item.href)}
    {@const active = isActive(item.href, $page.url.pathname)}
    <a
      href={item.href}
      aria-current={active ? 'page' : undefined}
      class="relative flex min-w-[44px] flex-1 flex-col items-center gap-0.5 rounded-full px-1 py-2 transition-colors duration-fast no-underline btn-tactile"
      style={active
        ? 'background: var(--accent-muted); color: var(--accent);'
        : 'color: var(--text-tertiary);'}
    >
      <item.icon size={21} strokeWidth={active ? 2.2 : 1.7} />
      <!-- nowrap: "Downloads" is ~50px at 11px and the cell floor is ~48px —
           it wrapped to two lines at ≤320px viewports. min-w 44px (was 56):
           six destinations must fit a 360px dock (6×44 + gaps ≤ inner width)
           while keeping every cell ≥ the 44px touch-target floor. -->
      <span class="text-2xs font-medium whitespace-nowrap">{item.label}</span>
    </a>
  {/each}

  <!-- Cleartext-HTTP security indicator (P0-4): an amber chip anchored above
       the pill — the six destinations never shift, and an HTTPS session
       renders nothing at all. -->
  <InsecureHttpWarning variant="dock" />
</nav>
