<script lang="ts">
  import { page } from '$app/stores';
  import InsecureHttpWarning from '$lib/components/Common/InsecureHttpWarning.svelte';

  // Folder browsing is a desktop destination only. The mobile dock has a hard
  // six-destination budget (BottomNav: 6 text tabs must fit a 360px bar), so a
  // seventh item would either wrap "Downloads" or shrink the touch targets below
  // the 44px floor. On a phone the same route is one tap from Browse, which
  // links it for that reason.
  const navItems = [
    { href: '/', label: 'Home' },
    { href: '/search', label: 'Search' },
    { href: '/genres', label: 'Browse' },
    { href: '/playlists', label: 'Playlists' },
    { href: '/downloads', label: 'Downloads' },
    // Settings is a first-class mobile destination (ticket 29.3) — it lives
    // in the dock instead of only in the desktop sidebar.
    { href: '/settings', label: 'Settings' },
  ];

  function isActive(href: string, pathname: string) {
    if (href === '/') return pathname === '/';
    return pathname.startsWith(href);
  }
</script>

<!--
  Full-width text tab bar (doc frame "Mobile 01 · Home"): a flat bar on the
  bottom edge — no floating pill, no glass — with a hairline top border. Text-
  only tabs per the doc.

  The active treatment is the doc's: a **bright label** and a small amber tick
  *above* it, not an amber label. The label colour is a state signal; the tick
  is the brand. (Both were amber before, which said the same thing twice and
  made the dock the loudest thing on a dark screen.)

  `padding-bottom: env()` keeps the labels above the Android gesture bar while
  the bar's background extends under it (`viewport-fit=cover`, app.html).
-->
<nav
  class="fixed left-0 right-0 bottom-0 z-40 flex items-stretch bg-[var(--color-surface-1)] border-t border-[var(--border)] pb-[env(safe-area-inset-bottom,0)]"
  aria-label="Bottom navigation"
>
  {#each navItems as item (item.href)}
    {@const active = isActive(item.href, $page.url.pathname)}
    <a
      href={item.href}
      aria-current={active ? 'page' : undefined}
      class="relative flex flex-1 items-center justify-center h-12 text-2xs no-underline btn-tactile {active
        ? 'font-semibold text-[var(--text-primary)]'
        : 'text-[var(--text-tertiary)]'}"
    >
      {#if active}
        <span
          aria-hidden="true"
          class="absolute left-1/2 -translate-x-1/2 top-3 h-0.5 w-1.5"
          style="background: var(--accent);"
        ></span>
      {/if}
      {item.label}
    </a>
  {/each}

  <!-- Cleartext-HTTP security indicator (P0-4): an amber chip anchored above
       the bar — the six destinations never shift, and an HTTPS session
       renders nothing at all. -->
  <InsecureHttpWarning variant="dock" />
</nav>
