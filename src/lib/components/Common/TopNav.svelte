<script lang="ts">
  import { page } from '$app/stores';
  import { getPlaylists } from '$lib/services/queries';
  import type { PlaylistRow } from '$lib/services/types';
  import InsecureHttpWarning from '$lib/components/Common/InsecureHttpWarning.svelte';

  /**
   * The tablet shell: a text nav bar in the top edge.
   *
   * Doc frame "Tablet 01 · Home" (design/resonance-design-system.figcraft,
   * 11626) — the wordmark on the left, the destinations centred, a search
   * affordance on the right, and a hairline under the whole bar. It is the
   * step between the mobile tab bar and the desktop rail: the content keeps
   * the full width, and the navigation does not cost a column.
   */
  const navItems = [
    { href: '/', label: 'Home' },
    { href: '/search', label: 'Search' },
    { href: '/genres', label: 'Browse' },
    { href: '/playlists', label: 'Playlists' },
    { href: '/downloads', label: 'Downloads' },
    { href: '/queue', label: 'Queue' },
  ];

  let playlists = $state<PlaylistRow[]>([]);

  function isActive(href: string, pathname: string) {
    if (href === '/') return pathname === '/';
    return pathname.startsWith(href);
  }

  $effect(() => {
    let cancelled = false;
    void (async () => {
      try {
        const rows = (await getPlaylists()).slice(0, 8);
        if (!cancelled) playlists = rows;
      } catch {
        // The bar stays label-only when the server is unreachable.
      }
    })();
    return () => {
      cancelled = true;
    };
  });
</script>

<!--
  Flat bar, hairline bottom border — the tablet mirror of the mobile tab bar
  and the desktop rail. No glass: the design's tablet bar is opaque, and the
  bar's own background is the surface colour.
-->
<header
  class="sticky top-0 z-40 flex items-center gap-6 h-[88px] px-12 bg-[var(--color-surface-0)] border-b border-[var(--border)]"
>
  <a href="/" class="no-underline btn-tactile shrink-0">
    <span
      class="text-2xl tracking-tight text-[var(--text-primary)]"
      style:font-family="var(--font-display)"
    >
      Resonance
    </span>
  </a>

  <nav aria-label="Main navigation" class="flex-1 flex justify-center">
    <ul class="flex items-center gap-6 list-none m-0 p-0">
      {#each navItems as item (item.href)}
        {@const active = isActive(item.href, $page.url.pathname)}
        <li>
          <a
            href={item.href}
            aria-current={active ? 'page' : undefined}
            class="text-xs no-underline btn-tactile {active
              ? 'text-[var(--text-primary)] font-medium'
              : 'text-[var(--text-tertiary)]'}"
          >
            {item.label}
          </a>
        </li>
      {/each}
    </ul>
  </nav>

  <div class="flex items-center gap-4 shrink-0">
    <a
      href="/search"
      aria-label="Search"
      class="text-sm no-underline btn-tactile text-[var(--text-tertiary)] hover:text-[var(--text-primary)]"
    >
      ⌕
    </a>
    <!-- Cleartext-HTTP security indicator (P0-4): renders nothing at all over
         HTTPS, so a secure session sees no change. -->
    <InsecureHttpWarning variant="sidebar" />
  </div>
</header>

<!--
  YOUR LIBRARY: the playlists, as a horizontal strip under the bar. On the
  desktop this list lives in the rail; the tablet has no rail, so it sits
  here instead — the same destinations, reachable without a column.
-->
{#if playlists.length > 0}
  <nav
    aria-label="Your library"
    class="flex items-center gap-5 overflow-x-auto px-12 py-3 border-b border-[var(--border)] bg-[var(--color-surface-0)]"
  >
    <span class="meta text-[var(--text-muted)] tracking-wider shrink-0">YOUR LIBRARY</span>
    {#each playlists as pl (pl.id)}
      <a
        href="/playlist/{pl.id}"
        class="text-xs no-underline btn-tactile truncate text-[var(--text-tertiary)] hover:text-[var(--text-primary)]"
      >
        {pl.name}
      </a>
    {/each}
  </nav>
{/if}
