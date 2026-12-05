<script lang="ts">
  import { page } from '$app/stores';
  import { onMount } from 'svelte';
  import { getPlaylists } from '$lib/services/queries';
  import type { PlaylistRow } from '$lib/services/types';
  import { downloads } from '$lib/stores/downloads.svelte';
  import { formatBytes } from '$lib/utils/format';
  import InsecureHttpWarning from '$lib/components/Common/InsecureHttpWarning.svelte';

  // Doc frame "Desktop 01 · Home" (design/resonance-design-system.figcraft,
  // Sidebar 8961): text-first rail — no icons, a search field under the
  // wordmark, a YOUR LIBRARY playlist list, and a storage footer.
  const navItems = [
    { href: '/', label: 'Home' },
    { href: '/search', label: 'Search' },
    { href: '/genres', label: 'Browse' },
    { href: '/folders', label: 'Folders' },
    { href: '/playlists', label: 'Playlists' },
    { href: '/downloads', label: 'Downloads' },
    { href: '/queue', label: 'Queue' },
  ];

  let playlists = $state<PlaylistRow[]>([]);

  function isActive(href: string, pathname: string) {
    if (href === '/') return pathname === '/';
    return pathname.startsWith(href);
  }

  onMount(async () => {
    try {
      playlists = (await getPlaylists()).slice(0, 8);
    } catch {
      // Rail stays label-only when the server is unreachable.
    }
  });
</script>

<aside
  class="w-[248px] shrink-0 flex flex-col h-screen sticky top-0 select-none bg-[var(--sidebar-bg)] border-r border-[var(--sidebar-border)]"
>
  <!-- Wordmark -->
  <div class="px-6 pt-7 pb-5">
    <a href="/" class="no-underline btn-tactile inline-block">
      <span
        class="text-xl tracking-tight text-[var(--text-primary)]"
        style:font-family="var(--font-display)"
      >
        Resonance
      </span>
    </a>
  </div>

  <!-- Search field (links to /search) -->
  <div class="px-4 pb-4">
    <a
      href="/search"
      class="flex items-center h-9 px-4 rounded-lg text-sm no-underline btn-tactile bg-[var(--color-surface-0)] border border-[var(--border)] text-[var(--text-muted)] hover:border-[var(--border-strong)]"
    >
      Search
    </a>
  </div>

  <!-- Primary Navigation: text rows, active row carries the 2px edge bar -->
  <nav aria-label="Main navigation">
    {#each navItems as item (item.href)}
      {@const active = isActive(item.href, $page.url.pathname)}
      <a
        href={item.href}
        aria-current={active ? 'page' : undefined}
        class="relative flex items-center h-8 pl-6 pr-4 text-sm font-medium no-underline btn-tactile rounded-r-lg hover:bg-[var(--sidebar-item-bg-hover)] {active
          ? 'bg-[var(--sidebar-item-bg-active)] text-[var(--sidebar-item-text-active)]'
          : 'text-[var(--sidebar-item-text)]'}"
      >
        {#if active}
          <span
            aria-hidden="true"
            class="absolute left-0 top-1/2 -translate-y-1/2 h-5 w-0.5 bg-[var(--accent)]"
          ></span>
        {/if}
        {item.label}
      </a>
    {/each}
  </nav>

  <!-- YOUR LIBRARY: real playlists from the connected server -->
  <div class="mt-8 min-h-0 overflow-y-auto">
    <p class="px-6 pb-2 meta text-[var(--text-muted)] tracking-wider">YOUR LIBRARY</p>
    {#each playlists as pl (pl.id)}
      <a
        href="/playlist/{pl.id}"
        class="flex items-center h-[30px] pl-6 pr-4 text-sm no-underline btn-tactile truncate text-[var(--sidebar-item-text)] hover:bg-[var(--sidebar-item-bg-hover)]"
      >
        {pl.name}
      </a>
    {/each}
  </div>

  <!-- Spacer -->
  <div class="flex-1"></div>

  <!-- Cleartext-HTTP security indicator (P0-4). Renders nothing for an
       HTTPS server — zero visual change when the connection is secure. -->
  <div class="px-4">
    <InsecureHttpWarning variant="sidebar" />
  </div>

  <!-- Storage footer + Settings, per the doc rail footer -->
  <div class="px-6 pb-4">
    <div class="mb-3 border-t border-[var(--sidebar-border)]"></div>
    <p class="meta text-[var(--text-muted)]">FLAC · 24/96</p>
    <p class="meta pb-3 text-[var(--text-muted)]">
      {#if downloads.storageUsage}
        {downloads.storageUsage.track_count} tracks · {formatBytes(
          downloads.storageUsage.cache_size_bytes,
        )}
      {:else}
        Offline cache
      {/if}
    </p>
    <a
      href="/settings"
      aria-current={$page.url.pathname.startsWith('/settings') ? 'page' : undefined}
      class="flex items-center h-8 text-sm font-medium no-underline btn-tactile hover:bg-[var(--sidebar-item-bg-hover)] rounded-r-lg {$page.url.pathname.startsWith(
        '/settings',
      )
        ? 'text-[var(--sidebar-item-text-active)]'
        : 'text-[var(--sidebar-item-text)]'}"
    >
      Settings
    </a>
    <p class="pt-2 meta truncate text-[var(--text-muted)]">Resonance v0.1.0 · Audiophile</p>
  </div>
</aside>
