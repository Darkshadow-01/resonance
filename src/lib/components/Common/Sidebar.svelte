<script lang="ts">
  import { page } from '$app/stores';
  import { Home, Search, ListMusic, CloudDownload, Settings } from '@lucide/svelte';

  const navItems = [
    { href: '/', label: 'Home', icon: Home },
    { href: '/search', label: 'Search', icon: Search },
    { href: '/playlists', label: 'Playlists', icon: ListMusic },
    { href: '/downloads', label: 'Downloads', icon: CloudDownload },
    { href: '/settings', label: 'Settings', icon: Settings },
  ];

  function isActive(href: string, pathname: string) {
    if (href === '/') return pathname === '/';
    return pathname.startsWith(href);
  }
</script>

<aside
  class="w-56 shrink-0 flex flex-col h-screen sticky top-0"
  style="background: var(--sidebar-bg); border-right: 1px solid var(--sidebar-border);"
>
  <div class="px-5 py-5">
    <h1
      class="text-xl font-bold tracking-wide"
      style="font-family: var(--font-display); color: var(--text-primary);"
    >
      Aurora
    </h1>
  </div>

  <nav class="flex-1 px-3">
    {#each navItems as item (item.href)}
      {@const active = isActive(item.href, $page.url.pathname)}
      <a
        href={item.href}
        class="flex items-center gap-3 px-3 py-2.5 rounded-lg text-sm font-medium transition-colors"
        style={active
          ? 'background: var(--sidebar-item-bg-active); color: var(--sidebar-item-text-active);'
          : 'color: var(--sidebar-item-text);'}
        onmouseenter={(e) => {
          if (!active) e.currentTarget.style.background = 'var(--sidebar-item-bg-hover)';
        }}
        onmouseleave={(e) => {
          if (!active) e.currentTarget.style.background = 'transparent';
        }}
      >
        <item.icon size={18} strokeWidth={active ? 2 : 1.5} />
        {item.label}
      </a>
    {/each}
  </nav>

  <div class="px-5 py-4" style="border-top: 1px solid var(--sidebar-border);">
    <p class="text-xs" style="color: var(--text-muted);">Aurora v0.1.0</p>
  </div>
</aside>
