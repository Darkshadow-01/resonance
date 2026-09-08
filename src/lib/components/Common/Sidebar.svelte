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
  class="w-56 shrink-0 bg-zinc-950 border-r border-zinc-800/50 flex flex-col h-screen sticky top-0"
>
  <div class="px-5 py-5">
    <h1 class="text-lg font-bold tracking-tight text-white">Aurora</h1>
  </div>

  <nav class="flex-1 px-3">
    {#each navItems as item (item.href)}
      {@const active = isActive(item.href, $page.url.pathname)}
      <a
        href={item.href}
        class="flex items-center gap-3 px-3 py-2.5 rounded-lg text-sm font-medium transition-colors {active
          ? 'bg-zinc-800 text-white'
          : 'text-zinc-400 hover:text-white hover:bg-zinc-800/50'}"
      >
        <item.icon size={18} strokeWidth={active ? 2 : 1.5} />
        {item.label}
      </a>
    {/each}
  </nav>

  <div class="px-5 py-4 border-t border-zinc-800/50">
    <p class="text-xs text-zinc-600">Aurora v0.1.0</p>
  </div>
</aside>
