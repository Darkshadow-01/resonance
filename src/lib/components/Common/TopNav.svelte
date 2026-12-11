<script lang="ts">
  import { page } from '$app/stores';
  import { getPlaylists } from '$lib/services/queries';
  import type { PlaylistRow } from '$lib/services/types';
  import InsecureHttpWarning from '$lib/components/Common/InsecureHttpWarning.svelte';

  const navItems = [
    { href: '/', label: 'Home' },
    { href: '/library', label: 'Library' },
    { href: '/?tab=albums', label: 'Albums' },
    { href: '/?tab=artists', label: 'Artists' },
    { href: '/?tab=starred', label: 'Favorites' },
    { href: '/genres', label: 'Browse' },
    { href: '/playlists', label: 'Playlists' },
    { href: '/downloads', label: 'Downloads' },
    { href: '/queue', label: 'Queue' },
  ];

  let playlists = $state<PlaylistRow[]>([]);

  function isActive(href: string, url: URL) {
    const pathname = url.pathname;
    const currentTab = url.searchParams.get('tab');
    if (href === '/') return pathname === '/' && (!currentTab || currentTab === 'discover');
    const qIdx = href.indexOf('?tab=');
    if (qIdx >= 0) {
      const targetTab = href.slice(qIdx + 5);
      return pathname === '/' && currentTab === targetTab;
    }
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

<header
  class="sticky top-0 z-40 flex items-center gap-3 lg:gap-6 min-h-[76px] py-3 px-5 lg:px-10 bg-[var(--color-surface-0)] border-b border-[var(--border)]"
>
  <a href="/" class="no-underline btn-tactile shrink-0">
    <span
      class="text-xl lg:text-2xl tracking-tight text-[var(--text-primary)]"
      style:font-family="var(--font-display)"
    >
      Resonance
    </span>
  </a>

  <nav aria-label="Main navigation" class="flex-1 min-w-0 flex justify-center">
    <ul
      class="flex flex-wrap items-center justify-center gap-x-3 gap-y-1 lg:gap-5 list-none m-0 p-0"
    >
      {#each navItems as item (item.href)}
        {@const active = isActive(item.href, $page.url)}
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

  <div class="flex items-center gap-3 shrink-0">
    <a
      href="/search"
      aria-label="Search"
      class="text-xs no-underline btn-tactile text-[var(--text-tertiary)] hover:text-[var(--text-primary)]"
    >
      Search
    </a>
    <a
      href="/settings"
      aria-label="Settings"
      class="text-xs no-underline btn-tactile text-[var(--text-tertiary)] hover:text-[var(--text-primary)]"
    >
      Settings
    </a>
    <InsecureHttpWarning variant="sidebar" />
  </div>
</header>

{#if playlists.length > 0}
  <nav
    aria-label="Your library"
    class="flex items-center gap-4 overflow-x-auto px-5 lg:px-10 py-3 border-b border-[var(--border)] bg-[var(--color-surface-0)]"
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
