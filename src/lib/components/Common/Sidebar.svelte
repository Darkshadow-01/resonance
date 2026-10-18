<script lang="ts">
  import { page } from '$app/stores';
  import {
    Home,
    Search,
    ListMusic,
    CloudDownload,
    Settings,
    Music,
    Tag,
    FolderTree,
  } from '@lucide/svelte';
  import InsecureHttpWarning from '$lib/components/Common/InsecureHttpWarning.svelte';

  // Folder browsing is a desktop destination only. The mobile dock has a hard
  // six-destination budget (BottomNav: 6 × 44px must fit a 360px pill), so a
  // seventh item would either wrap "Downloads" or shrink the touch targets below
  // the 44px floor. On a phone the same route is one tap from Browse, which
  // links it for that reason.
  const navItems = [
    { href: '/', label: 'Home', icon: Home },
    { href: '/search', label: 'Search', icon: Search },
    { href: '/genres', label: 'Browse', icon: Tag },
    { href: '/folders', label: 'Folders', icon: FolderTree },
    { href: '/playlists', label: 'Playlists', icon: ListMusic },
    { href: '/downloads', label: 'Downloads', icon: CloudDownload },
  ];

  function isActive(href: string, pathname: string) {
    if (href === '/') return pathname === '/';
    return pathname.startsWith(href);
  }
</script>

<aside
  class="w-56 shrink-0 flex flex-col h-screen sticky top-0 select-none"
  style="background: var(--sidebar-bg); border-right: var(--border-w) solid var(--sidebar-border);"
>
  <!-- Logo -->
  <div class="px-5 pt-6 pb-5">
    <a href="/" class="flex items-center gap-2.5 no-underline group btn-tactile">
      <div
        class="w-8 h-8 rounded-lg flex items-center justify-center transition-colors duration-fast"
        style="background: linear-gradient(135deg, var(--color-amber-400), var(--color-coral-500)); box-shadow: var(--shadow-brand);"
      >
        <!-- Icon on the amber brand mark: reads --color-surface-0 (the amber-ink
             token, 8.8:1 contrast) instead of a literal hex value. -->
        <Music size={16} style="color: var(--color-surface-0);" strokeWidth={2.5} />
      </div>
      <!-- Brand mark, not a heading: it used to be a second <h1> sitting above
           every page's own <h1> (and font-bold on Instrument Serif, which ships
           400 only, was synthesizing a weight DESIGN.md §3 bans for display type). -->
      <span
        class="text-xl tracking-tight"
        style="font-family: var(--font-display); color: var(--text-primary);"
      >
        Resonance
      </span>
    </a>
  </div>

  <!-- Primary Navigation -->
  <nav class="px-3 space-y-1" aria-label="Main navigation">
    {#each navItems as item (item.href)}
      {@const active = isActive(item.href, $page.url.pathname)}
      <a
        href={item.href}
        aria-current={active ? 'page' : undefined}
        class="flex items-center gap-3 px-3 py-2.5 rounded-xl text-sm font-medium no-underline btn-tactile hover:bg-[var(--sidebar-item-bg-hover)]"
        style={active
          ? 'background: var(--sidebar-item-bg-active); color: var(--sidebar-item-text-active); font-weight: 600;'
          : 'color: var(--sidebar-item-text);'}
      >
        <item.icon size={18} strokeWidth={active ? 2.2 : 1.8} />
        {item.label}
      </a>
    {/each}
  </nav>

  <!-- Spacer -->
  <div class="flex-1"></div>

  <!-- Cleartext-HTTP security indicator (P0-4). Renders nothing for an
       HTTPS server — zero visual change when the connection is secure. -->
  <div class="px-3">
    <InsecureHttpWarning variant="sidebar" />
  </div>

  <!-- Settings & Version Footer -->
  <div class="px-3 pb-4">
    <div class="mx-2 mb-2" style="border-top: var(--border-w) solid var(--sidebar-border);"></div>
    <a
      href="/settings"
      aria-current={$page.url.pathname.startsWith('/settings') ? 'page' : undefined}
      class="flex items-center gap-3 px-3 py-2 rounded-xl text-sm font-medium no-underline btn-tactile hover:bg-[var(--sidebar-item-bg-hover)]"
      style={$page.url.pathname.startsWith('/settings')
        ? 'background: var(--sidebar-item-bg-active); color: var(--sidebar-item-text-active); font-weight: 600;'
        : 'color: var(--sidebar-item-text);'}
    >
      <Settings size={18} strokeWidth={$page.url.pathname.startsWith('/settings') ? 2.2 : 1.8} />
      Settings
    </a>
    <p class="px-3 pt-2 meta truncate" style="color: var(--text-muted);">
      Resonance v0.1.0 · Audiophile
    </p>
  </div>
</aside>
