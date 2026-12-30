<script lang="ts">
  import { page } from '$app/stores';
  import { onMount } from 'svelte';
  import {
    getPlaylists,
    getTracksByAlbum,
    getPlaylistTracks,
    getAlbumsByArtist,
  } from '$lib/services/queries';
  import type { PlaylistRow, PinnedComfort, TrackRow } from '$lib/services/types';
  import { pinned } from '$lib/stores/pinned.svelte';
  import { player } from '$lib/stores/player.svelte';
  import { auth } from '$lib/stores/auth.svelte';
  import { commandPalette } from '$lib/stores/commandPalette.svelte';
  import { layoutPrefs } from '$lib/stores/layout.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { isNavItemActive, PRIMARY_NAV_ITEMS, SECONDARY_NAV_ITEMS } from '$lib/navigation/routes';
  import Artwork from '$lib/components/Common/Artwork.svelte';
  import BrandMark from '$lib/components/Common/BrandMark.svelte';
  import { Kbd, Separator } from '$lib/components/ui';
  import {
    Home,
    Disc3,
    Library,
    Users,
    Compass,
    Heart,
    ListMusic,
    Folder,
    Download,
    ListOrdered,
    Search,
    Settings,
    PanelLeftClose,
    PanelLeftOpen,
    PanelTop,
    PanelBottom,
    Sparkles,
    Play,
  } from '@lucide/svelte';

  let playlists = $state<PlaylistRow[]>([]);

  const collapsed = $derived(layoutPrefs.sidebarCollapsed);

  const spotlightShortcut =
    typeof navigator !== 'undefined' && /mac/i.test(navigator.platform ?? '') ? '⌘K' : 'Ctrl K';

  const ICON_BY_HREF: Record<string, typeof Home> = {
    '/': Home,
    '/search': Search,
    '/shelf': Disc3,
    '/library': Library,
    '/?tab=albums': Disc3,
    '/?tab=artists': Users,
    '/genres': Compass,
    '/?tab=starred': Heart,
    '/playlists': ListMusic,
    '/folders': Folder,
    '/downloads': Download,
    '/queue': ListOrdered,
  };

  function pinnedHref(item: PinnedComfort): string {
    return `/${item.kind}/${item.entity_id}`;
  }

  async function quickPlayPinned(item: PinnedComfort) {
    try {
      let tracks: TrackRow[] = [];
      if (item.kind === 'album') {
        tracks = await getTracksByAlbum(item.entity_id);
      } else if (item.kind === 'playlist') {
        tracks = await getPlaylistTracks(item.entity_id);
      } else if (item.kind === 'artist') {
        const albums = await getAlbumsByArtist(item.entity_id);
        const pages = await Promise.all(albums.slice(0, 5).map((a) => getTracksByAlbum(a.id)));
        tracks = pages.flat();
      }
      if (tracks.length > 0) {
        await player.playCollection(tracks);
      }
    } catch {
      // Offline / missing tracks — navigation remains available on row link.
    }
  }

  onMount(async () => {
    void pinned.load();
    try {
      playlists = (await getPlaylists()).slice(0, 8);
    } catch {
      // Rail stays label-only when the server is unreachable.
    }
  });
</script>

<aside
  aria-label="Library navigation"
  class="relative z-20 shrink-0 flex flex-col h-[calc(100vh-1.5rem)] my-3 ml-3 rounded-2xl lg-panel select-none transition-[width] duration-300 ease-[cubic-bezier(0.16,1,0.3,1)] {collapsed
    ? 'w-[70px]'
    : 'w-[248px]'}"
>
  <!-- Wordmark + Collapse Toggle -->
  <div class="flex items-center {collapsed ? 'justify-center px-2' : 'justify-between px-4'} pt-4 pb-3">
    <a
      href="/"
      class="flex items-center gap-2.5 no-underline btn-tactile min-w-0"
      aria-label="Resonance home"
    >
      <BrandMark size={24} />
      {#if !collapsed}
        <span
          class="text-xl tracking-tight text-[var(--text-primary)] truncate"
          style:font-family="var(--font-display)"
        >
          Resonance
        </span>
      {/if}
    </a>
    {#if !collapsed}
      <button
        type="button"
        onclick={() => layoutPrefs.toggleSidebar()}
        aria-label="Collapse sidebar"
        title="Collapse sidebar"
        class="w-7 h-7 rounded-lg flex items-center justify-center text-[var(--text-tertiary)] hover:text-[var(--text-primary)] hover:bg-[rgba(255,255,255,0.08)] transition-colors cursor-pointer shrink-0"
      >
        <PanelLeftClose size={15} />
      </button>
    {/if}
  </div>

  {#if collapsed}
    <div class="flex justify-center pb-2">
      <button
        type="button"
        onclick={() => layoutPrefs.toggleSidebar()}
        aria-label="Expand sidebar"
        title="Expand sidebar"
        class="w-9 h-9 rounded-xl flex items-center justify-center text-[var(--text-tertiary)] hover:text-[var(--text-primary)] hover:bg-[rgba(255,255,255,0.08)] transition-colors cursor-pointer"
      >
        <PanelLeftOpen size={16} />
      </button>
    </div>
  {/if}

  <!-- Command & Search field -->
  <div class="px-3 pb-3">
    {#if collapsed}
      <button
        type="button"
        onclick={() => commandPalette.open()}
        aria-label="Open command bar ({spotlightShortcut} or :)"
        title="Search & commands ({spotlightShortcut} or :)"
        class="w-full h-9 rounded-xl flex items-center justify-center bg-[rgba(255,255,255,0.05)] border border-[rgba(255,255,255,0.1)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[rgba(255,255,255,0.1)] transition-colors cursor-pointer"
      >
        <Search size={15} />
      </button>
    {:else}
      <button
        type="button"
        onclick={() => commandPalette.open()}
        class="w-full flex items-center gap-2 h-9 px-3 rounded-xl bg-[rgba(255,255,255,0.045)] border border-[rgba(255,255,255,0.1)] hover:border-[rgba(255,255,255,0.2)] hover:bg-[rgba(255,255,255,0.08)] transition-colors cursor-pointer text-left"
        aria-label="Open command palette ({spotlightShortcut} or :)"
      >
        <Search size={14} class="text-[var(--text-muted)] shrink-0" />
        <span class="flex-1 min-w-0 text-xs text-[var(--text-muted)] truncate">
          Search or :command
        </span>
        <Kbd>{spotlightShortcut}</Kbd>
      </button>
    {/if}
  </div>

  <!-- Primary Navigation -->
  <nav aria-label="Main navigation" class="px-2 space-y-0.5">
    {#each PRIMARY_NAV_ITEMS as item (item.href)}
      {@const active = isNavItemActive(item.href, $page.url)}
      {@const Icon = ICON_BY_HREF[item.href] ?? Home}
      <a
        href={item.href}
        data-tour={item.href === '/'
          ? 'nav-home'
          : item.href === '/library'
            ? 'nav-library'
            : undefined}
        aria-current={active ? 'page' : undefined}
        aria-label={collapsed ? item.label : undefined}
        title={collapsed ? item.label : undefined}
        class="group relative flex items-center {collapsed
          ? 'justify-center px-0'
          : 'gap-2.5 px-3'} h-9 rounded-xl text-sm font-medium no-underline btn-tactile transition-colors {active
          ? 'bg-[rgba(255,255,255,0.12)] text-[var(--text-primary)] shadow-[inset_0_1px_0_rgba(255,255,255,0.16)]'
          : 'text-[var(--sidebar-item-text)] hover:text-[var(--text-primary)] hover:bg-[rgba(255,255,255,0.06)]'}"
      >
        <Icon
          size={16}
          strokeWidth={active ? 2.1 : 1.75}
          class={active ? 'text-[var(--accent)] shrink-0' : 'text-[var(--text-tertiary)] group-hover:text-[var(--text-primary)] shrink-0'}
        />
        {#if !collapsed}
          <span class="truncate">{item.label}</span>
        {/if}
      </a>
    {/each}
  </nav>

  <!-- Scrollable Library & Pinned Comforts -->
  <div class="mt-4 flex-1 min-h-0 overflow-y-auto px-2 scrollbar-hide">
    {#if !collapsed && pinned.items.length > 0}
      <div class="mb-4" role="group" aria-label="Pinned comforts">
        <p class="px-3 pb-1.5 text-[11px] font-medium text-[var(--text-muted)]">Pinned</p>
        {#each pinned.items as item (`${item.kind}:${item.entity_id}`)}
          {@const href = pinnedHref(item)}
          {@const active = $page.url.pathname === href}
          {@const coverUrl = getCoverArtUrl(auth, item.cover_art, '100')}
          <div
            class="group relative flex items-center gap-2.5 px-2.5 py-1.5 rounded-xl hover:bg-[rgba(255,255,255,0.06)] transition-colors {active
              ? 'bg-[rgba(255,255,255,0.1)]'
              : ''}"
          >
            <a
              {href}
              class="flex-1 min-w-0 flex items-center gap-2.5 no-underline btn-tactile"
              aria-current={active ? 'page' : undefined}
            >
              <Artwork
                src={coverUrl}
                alt=""
                letterFallback={item.title[0]?.toUpperCase()}
                fadeIn={false}
                className="w-8 h-8 rounded-lg shrink-0 shadow-sm"
              />
              <div class="min-w-0 flex-1">
                <p
                  class="text-xs font-medium truncate {active
                    ? 'text-[var(--text-primary)]'
                    : 'text-[var(--text-secondary)]'}"
                >
                  {item.title}
                </p>
                <p class="text-[11px] truncate text-[var(--text-muted)]">
                  {item.subtitle || item.kind}
                </p>
              </div>
            </a>
            <button
              type="button"
              onclick={() => void quickPlayPinned(item)}
              aria-label="Play {item.title}"
              class="opacity-0 group-hover:opacity-100 focus:opacity-100 w-7 h-7 rounded-full flex items-center justify-center shrink-0 transition-opacity bg-[var(--accent)] text-[var(--color-surface-0)] cursor-pointer"
            >
              <Play size={11} fill="currentColor" />
            </button>
          </div>
        {/each}
      </div>
    {/if}

    {#if !collapsed}
      <p class="px-3 pb-1.5 text-[11px] font-medium text-[var(--text-muted)]">Your library</p>
    {/if}
    <nav aria-label="Your library" class="space-y-0.5">
      {#each SECONDARY_NAV_ITEMS as item (item.href)}
        {@const active = isNavItemActive(item.href, $page.url)}
        {@const Icon = ICON_BY_HREF[item.href] ?? ListMusic}
        <a
          href={item.href}
          data-tour={item.href === '/queue' ? 'nav-queue' : undefined}
          aria-current={active ? 'page' : undefined}
          aria-label={collapsed ? item.label : undefined}
          title={collapsed ? item.label : undefined}
          class="group relative flex items-center {collapsed
            ? 'justify-center px-0'
            : 'gap-2.5 px-3'} h-8 rounded-xl text-xs font-medium no-underline btn-tactile transition-colors {active
            ? 'bg-[rgba(255,255,255,0.1)] text-[var(--text-primary)]'
            : 'text-[var(--sidebar-item-text)] hover:text-[var(--text-primary)] hover:bg-[rgba(255,255,255,0.06)]'}"
        >
          <Icon
            size={15}
            class={active ? 'text-[var(--accent)] shrink-0' : 'text-[var(--text-muted)] group-hover:text-[var(--text-primary)] shrink-0'}
          />
          {#if !collapsed}
            <span class="truncate">{item.label}</span>
          {/if}
        </a>
      {/each}

      {#if !collapsed && playlists.length > 0}
        <div class="pt-3 mt-2">
          <p class="px-3 pb-1.5 text-[11px] font-medium text-[var(--text-muted)]">Playlists</p>
          {#each playlists as pl (pl.id)}
            {@const plHref = `/playlist/${pl.id}`}
            {@const active = $page.url.pathname === plHref}
            <a
              href={plHref}
              aria-current={active ? 'page' : undefined}
              class="flex items-center h-7 px-3 text-xs no-underline btn-tactile truncate rounded-lg hover:bg-[rgba(255,255,255,0.06)] {active
                ? 'bg-[rgba(255,255,255,0.1)] text-[var(--text-primary)] font-medium'
                : 'text-[var(--text-tertiary)] hover:text-[var(--text-primary)]'}"
            >
              {pl.name}
            </a>
          {/each}
        </div>
      {/if}
    </nav>
  </div>

  <!-- Chilpa Workspace Controls + Settings Footer -->
  <div class="px-2 pb-2.5 pt-2">
    <Separator class="mb-2" />
    <div class="flex items-center {collapsed ? 'flex-col gap-1' : 'justify-between gap-1 px-1'}">
      <a
        href="/settings"
        data-tour="nav-settings"
        aria-current={isNavItemActive('/settings', $page.url) ? 'page' : undefined}
        aria-label={collapsed ? 'Settings' : undefined}
        title={collapsed ? 'Settings' : undefined}
        class="flex items-center {collapsed
          ? 'justify-center w-9'
          : 'gap-2 px-2.5 flex-1'} h-8 rounded-xl text-xs font-medium no-underline btn-tactile hover:bg-[rgba(255,255,255,0.06)] {isNavItemActive(
          '/settings',
          $page.url,
        )
          ? 'text-[var(--text-primary)] bg-[rgba(255,255,255,0.1)]'
          : 'text-[var(--sidebar-item-text)]'}"
      >
        <Settings size={15} class="shrink-0" />
        {#if !collapsed}
          <span class="truncate">Settings</span>
        {/if}
      </a>
      <button
        type="button"
        data-tour="dock-toggle"
        onclick={() => layoutPrefs.toggleDockPosition()}
        aria-label="Move playback bar to {layoutPrefs.dockPosition === 'bottom' ? 'top' : 'bottom'}"
        title="Dock player at {layoutPrefs.dockPosition === 'bottom' ? 'top' : 'bottom'}"
        class="w-8 h-8 rounded-lg flex items-center justify-center text-[var(--text-tertiary)] hover:text-[var(--text-primary)] hover:bg-[rgba(255,255,255,0.08)] transition-colors cursor-pointer shrink-0"
      >
        {#if layoutPrefs.dockPosition === 'bottom'}
          <PanelTop size={14} />
        {:else}
          <PanelBottom size={14} />
        {/if}
      </button>
      <button
        type="button"
        onclick={() => layoutPrefs.toggleAmbientGlow()}
        aria-label="{layoutPrefs.ambientGlow ? 'Disable' : 'Enable'} ambient color wash"
        aria-pressed={layoutPrefs.ambientGlow}
        title="Ambient color wash"
        class="w-8 h-8 rounded-lg flex items-center justify-center transition-colors cursor-pointer shrink-0 {layoutPrefs.ambientGlow
          ? 'text-[var(--accent)] hover:bg-[rgba(255,255,255,0.08)]'
          : 'text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-[rgba(255,255,255,0.08)]'}"
      >
        <Sparkles size={14} />
      </button>
    </div>
  </div>
</aside>
