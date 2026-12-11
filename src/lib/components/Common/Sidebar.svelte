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
  import { getCoverArtUrl } from '$lib/services/coverart';
  import Artwork from '$lib/components/Common/Artwork.svelte';
  import { Play } from '@lucide/svelte';

  const navItems = [
    { href: '/', label: 'Home' },
    { href: '/library', label: 'Library' },
    { href: '/?tab=albums', label: 'Albums' },
    { href: '/?tab=artists', label: 'Artists' },
    { href: '/genres', label: 'Browse' },
  ];

  const libraryItems = [
    { href: '/?tab=starred', label: 'Favorites' },
    { href: '/playlists', label: 'Playlists' },
    { href: '/folders', label: 'Folders' },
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
      const first = tracks[0];
      if (first) {
        await player.playTrack(first, tracks);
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
      {@const active = isActive(item.href, $page.url)}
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

  <!-- Pinned Comforts & YOUR LIBRARY -->
  <div class="mt-7 min-h-0 overflow-y-auto">
    {#if pinned.items.length > 0}
      <div class="mb-6" aria-label="Pinned comforts">
        <p class="px-6 pb-2 meta text-[var(--text-muted)] tracking-wider">PINNED</p>
        {#each pinned.items as item (`${item.kind}:${item.entity_id}`)}
          {@const href = pinnedHref(item)}
          {@const active = $page.url.pathname === href}
          {@const coverUrl = getCoverArtUrl(auth, item.cover_art, '100')}
          <div
            class="group relative flex items-center gap-2.5 pl-6 pr-3 py-1.5 rounded-r-lg hover:bg-[var(--sidebar-item-bg-hover)] {active
              ? 'bg-[var(--sidebar-item-bg-active)]'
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
                className="w-8 h-8 rounded-md shrink-0"
              />
              <div class="min-w-0 flex-1">
                <p
                  class="text-sm font-medium truncate {active
                    ? 'text-[var(--sidebar-item-text-active)]'
                    : 'text-[var(--sidebar-item-text)]'}"
                >
                  {item.title}
                </p>
                <p
                  class="text-xs truncate capitalize {active
                    ? 'text-[var(--text-secondary)]'
                    : 'text-[var(--text-muted)]'}"
                >
                  {item.subtitle || item.kind}
                </p>
              </div>
            </a>
            <button
              type="button"
              onclick={() => void quickPlayPinned(item)}
              aria-label="Play {item.title}"
              class="opacity-0 group-hover:opacity-100 focus:opacity-100 w-7 h-7 rounded-full flex items-center justify-center shrink-0 transition-opacity bg-[var(--accent)] text-[var(--button-primary-text)]"
            >
              <Play size={12} fill="currentColor" />
            </button>
          </div>
        {/each}
      </div>
    {/if}

    <p class="px-6 pb-2 meta text-[var(--text-muted)] tracking-wider">YOUR LIBRARY</p>
    <nav aria-label="Your library">
      {#each libraryItems as item (item.href)}
        {@const active = isActive(item.href, $page.url)}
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

      {#each playlists as pl (pl.id)}
        {@const plHref = `/playlist/${pl.id}`}
        {@const active = $page.url.pathname === plHref}
        <a
          href={plHref}
          aria-current={active ? 'page' : undefined}
          class="relative flex items-center h-[30px] pl-6 pr-4 text-sm no-underline btn-tactile truncate rounded-r-lg hover:bg-[var(--sidebar-item-bg-hover)] {active
            ? 'bg-[var(--sidebar-item-bg-active)] text-[var(--sidebar-item-text-active)]'
            : 'text-[var(--sidebar-item-text)]'}"
        >
          {#if active}
            <span
              aria-hidden="true"
              class="absolute left-0 top-1/2 -translate-y-1/2 h-4 w-0.5 bg-[var(--accent)]"
            ></span>
          {/if}
          {pl.name}
        </a>
      {/each}
    </nav>
  </div>

  <!-- Spacer -->
  <div class="flex-1"></div>

  <!-- Settings footer -->
  <div class="px-6 pb-4">
    <div class="mb-3 border-t border-[var(--sidebar-border)]"></div>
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
  </div>
</aside>
