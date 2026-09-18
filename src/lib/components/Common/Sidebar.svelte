<script lang="ts">
  import { page } from '$app/stores';
  import {
    Home,
    Search,
    CloudDownload,
    Settings,
    Disc3,
    Users,
    ListMusic,
    Heart,
    Music,
  } from '@lucide/svelte';

  const mainNav = [
    { href: '/', label: 'Home', icon: Home },
    { href: '/search', label: 'Search', icon: Search },
    { href: '/playlists', label: 'Playlists', icon: ListMusic },
  ];

  const libraryNav = [
    { href: '/?tab=artists', label: 'Artists', icon: Users },
    { href: '/?tab=albums', label: 'Albums', icon: Disc3 },
    { href: '/?tab=starred', label: 'Favorites', icon: Heart },
    { href: '/downloads', label: 'Downloads', icon: CloudDownload },
  ];

  function isActive(href: string, pathname: string) {
    if (href === '/') return pathname === '/';
    return pathname.startsWith(href);
  }
</script>

<aside
  class="w-56 shrink-0 flex flex-col h-screen sticky top-0 select-none"
  style="background: var(--sidebar-bg); border-right: 1px solid var(--sidebar-border);"
>
  <!-- Logo -->
  <div class="px-5 pt-6 pb-4">
    <a href="/" class="flex items-center gap-2.5 no-underline">
      <div
        class="w-8 h-8 rounded-lg flex items-center justify-center"
        style="background: linear-gradient(135deg, var(--color-gold-500), var(--color-amber-400));"
      >
        <Music size={16} style="color: white;" strokeWidth={2.5} />
      </div>
      <h1
        class="text-lg font-bold tracking-tight"
        style="font-family: var(--font-display); color: var(--text-primary);"
      >
        Aurora
      </h1>
    </a>
  </div>

  <!-- Main Nav -->
  <nav class="px-3 mb-2" aria-label="Main navigation">
    {#each mainNav as item (item.href)}
      {@const active = isActive(item.href, $page.url.pathname)}
      <a
        href={item.href}
        aria-current={active ? 'page' : undefined}
        class="flex items-center gap-3 px-3 py-2 rounded-lg text-sm font-medium transition-all duration-150 no-underline"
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
        <item.icon size={18} strokeWidth={active ? 2.2 : 1.8} />
        {item.label}
      </a>
    {/each}
  </nav>

  <!-- Divider -->
  <div class="mx-5 my-2" style="border-top: 1px solid var(--sidebar-border);"></div>

  <!-- Library Section -->
  <div class="px-3 mb-2">
    <h2
      class="px-3 py-1.5 text-2xs font-semibold uppercase tracking-widest"
      style="color: var(--text-muted);"
    >
      Library
    </h2>
    {#each libraryNav as item (item.href)}
      {@const active = $page.url.searchParams.get('tab') === item.href.split('tab=')[1]}
      <a
        href={item.href}
        aria-current={active ? 'page' : undefined}
        class="flex items-center gap-3 px-3 py-2 rounded-lg text-sm font-medium transition-all duration-150 no-underline"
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
        <item.icon size={18} strokeWidth={active ? 2.2 : 1.8} />
        {item.label}
      </a>
    {/each}
  </div>

  <!-- Spacer -->
  <div class="flex-1"></div>

  <!-- Settings + Version -->
  <div class="px-3 pb-4">
    <div class="mx-2 mb-2" style="border-top: 1px solid var(--sidebar-border);"></div>
    <a
      href="/settings"
      class="flex items-center gap-3 px-3 py-2 rounded-lg text-sm font-medium transition-all duration-150 no-underline"
      style="color: var(--sidebar-item-text);"
      onmouseenter={(e) => (e.currentTarget.style.background = 'var(--sidebar-item-bg-hover)')}
      onmouseleave={(e) => (e.currentTarget.style.background = 'transparent')}
    >
      <Settings size={18} strokeWidth={1.8} />
      Settings
    </a>
    <p class="px-3 pt-1 text-2xs" style="color: var(--text-muted);">Aurora v0.1.0</p>
  </div>
</aside>
