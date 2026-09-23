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

<nav
  class="fixed bottom-0 left-0 right-0 z-40 flex items-center justify-around px-2 pb-[env(safe-area-inset-bottom)]"
  style="background: var(--color-surface-1); border-top: 1px solid var(--border);"
  aria-label="Bottom navigation"
>
  {#each navItems as item (item.href)}
    {@const active = isActive(item.href, $page.url.pathname)}
    <a
      href={item.href}
      aria-current={active ? 'page' : undefined}
      class="relative flex flex-col items-center gap-0.5 py-2.5 px-4 rounded-xl transition-all duration-120 no-underline min-w-[64px] btn-tactile"
      style={active ? 'color: var(--accent);' : 'color: var(--text-tertiary);'}
    >
      <item.icon size={21} strokeWidth={active ? 2.2 : 1.7} />
      {#if active}
        <span
          class="absolute bottom-1 w-1 h-1 rounded-full"
          style="background: var(--color-amber-400);"
        ></span>
      {/if}
      <span class="text-2xs font-medium">{item.label}</span>
    </a>
  {/each}
</nav>
