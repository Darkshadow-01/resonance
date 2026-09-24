<script lang="ts">
  import { auth } from '$lib/stores/auth.svelte';
  import { runSync } from '$lib/services/sync';
  import { getAllAlbums, getAllArtists, getStarred, getDiscoverPicks } from '$lib/services/queries';
  import type { AlbumRow, ArtistRow as ArtistRowData, TrackRow } from '$lib/services/types';
  import { listen } from '@tauri-apps/api/event';
  import AlbumCard from '$lib/components/Library/AlbumCard.svelte';
  import TrackRowComponent from '$lib/components/Library/TrackRow.svelte';
  import { RefreshCw, Heart, Sparkles, Disc3, Users, ArrowRight } from '@lucide/svelte';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';
  import Skeleton from '$lib/components/Common/Skeleton.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { page } from '$app/stores';
  import { goto } from '$app/navigation';

  const PAGE_SIZE = 60;

  let albums: AlbumRow[] = $state([]);
  let artists: ArtistRowData[] = $state([]);
  let starredAlbums: AlbumRow[] = $state([]);
  let starredArtists: ArtistRowData[] = $state([]);
  let starredTracks: TrackRow[] = $state([]);
  let randomAlbums: AlbumRow[] = $state([]);
  let isSyncing = $state(false);
  let syncProgressText = $state('');
  let syncError = $state('');
  let activeTab: 'discover' | 'albums' | 'artists' | 'starred' = $state('discover');
  let albumsOffset = $state(0);
  let albumsLoading = $state(false);
  let albumsExhausted = $state(false);
  let albumsSentinel: HTMLElement | undefined = $state();

  const VALID_TABS = ['discover', 'albums', 'artists', 'starred'] as const;

  // Sync tab state with URL ?tab= param
  $effect(() => {
    const tabParam = $page.url.searchParams.get('tab');
    if (tabParam && (VALID_TABS as readonly string[]).includes(tabParam)) {
      activeTab = tabParam as typeof activeTab;
    } else {
      activeTab = 'discover';
    }
  });

  function switchTab(tab: typeof activeTab) {
    const url = tab === 'discover' ? '/' : `/?tab=${tab}`;
    goto(url, { replaceState: true, noScroll: true });
  }

  $effect(() => {
    let unlisten: (() => void) | undefined;
    if (auth.isAuthenticated) {
      loadLibrary();
      listen<string>('sync-progress', (event) => {
        syncProgressText = event.payload;
      }).then((u) => (unlisten = u));
    }
    return () => {
      if (unlisten) unlisten();
    };
  });

  async function loadLibrary() {
    try {
      albums = await getAllAlbums(PAGE_SIZE, 0);
      albumsOffset = albums.length;
      albumsExhausted = albums.length < PAGE_SIZE;
      artists = await getAllArtists();
      await loadStarred();

      try {
        randomAlbums = await getDiscoverPicks();
      } catch {
        // Fallback: first 12 if discover command unavailable
        randomAlbums = albums.slice(0, 12);
      }

      if (albums.length === 0 && artists.length === 0) {
        await sync();
      }
    } catch (e: unknown) {
      console.error('Failed to load library:', e instanceof Error ? e.message : String(e));
    }
  }

  async function loadMoreAlbums() {
    if (albumsLoading || albumsExhausted) return;
    albumsLoading = true;
    try {
      const next = await getAllAlbums(PAGE_SIZE, albumsOffset);
      if (next.length === 0) {
        albumsExhausted = true;
      } else {
        const seen = new Set(albums.map((a) => a.id));
        const fresh = next.filter((a) => !seen.has(a.id));
        albums = [...albums, ...fresh];
        albumsOffset += next.length;
        if (next.length < PAGE_SIZE) albumsExhausted = true;
      }
    } catch (e: unknown) {
      console.error('Failed to load more albums:', e instanceof Error ? e.message : String(e));
    } finally {
      albumsLoading = false;
    }
  }

  // Infinite scroll: load next album page when sentinel enters viewport
  $effect(() => {
    const el = albumsSentinel;
    if (!el || activeTab !== 'albums') return;
    const io = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) loadMoreAlbums();
      },
      { rootMargin: '400px' },
    );
    io.observe(el);
    return () => io.disconnect();
  });

  async function loadStarred() {
    try {
      const starred = await getStarred();
      starredAlbums = starred.albums;
      starredArtists = starred.artists;
      starredTracks = starred.tracks;
    } catch (e: unknown) {
      console.error('Failed to load starred:', e instanceof Error ? e.message : String(e));
    }
  }

  async function sync() {
    isSyncing = true;
    syncError = '';
    try {
      await runSync({
        onSuccess: async () => {
          albums = await getAllAlbums(PAGE_SIZE, 0);
          albumsOffset = albums.length;
          albumsExhausted = albums.length < PAGE_SIZE;
          artists = await getAllArtists();
          await loadStarred();
          try {
            randomAlbums = await getDiscoverPicks();
          } catch {
            randomAlbums = albums.slice(0, 12);
          }
        },
        onError: (msg) => {
          syncError = msg;
        },
      });
    } finally {
      isSyncing = false;
    }
  }

  function getGreeting() {
    const h = new Date().getHours();
    if (h < 12) return 'Good morning';
    if (h < 18) return 'Good afternoon';
    return 'Good evening';
  }
</script>

{#if !auth.isInitialized}
  <div class="min-h-screen flex items-center justify-center">
    <div
      class="w-8 h-8 border-2 rounded-full animate-spin"
      style="border-color: rgba(255,255,255,0.15); border-top-color: var(--accent);"
    ></div>
  </div>
{:else if auth.isAuthenticated}
  <div class="min-h-full">
    <!-- Header -->
    <header class="sticky top-0 z-30" style="background: var(--color-surface-0);">
      <div class="flex items-center justify-between px-4 sm:px-8 py-4">
        <div class="flex items-center gap-3">
          <h1
            class="text-lg sm:text-2xl font-bold tracking-tight"
            style="color: var(--text-primary); font-family: var(--font-heading); font-style: italic;"
          >
            {getGreeting()}
          </h1>
        </div>
        <div class="flex items-center gap-2">
          <button onclick={sync} disabled={isSyncing} class="btn btn-secondary btn-sm">
            <RefreshCw size={13} class={isSyncing ? 'animate-spin' : ''} />
            <span class="hidden sm:inline"
              >{isSyncing ? syncProgressText || 'Syncing' : 'Sync'}</span
            >
          </button>
        </div>
      </div>

      <!-- Tabs -->
      <div
        class="flex items-center gap-1 px-4 sm:px-8 pb-3 overflow-x-auto scrollbar-hide"
        role="tablist"
        aria-label="Browse library"
      >
        {#each [{ id: 'discover', label: 'Listen Now', icon: Sparkles }, { id: 'albums', label: 'Albums', icon: Disc3 }, { id: 'artists', label: 'Artists', icon: Users }, { id: 'starred', label: 'Favorites', icon: Heart }] as tab (tab.id)}
          <button
            role="tab"
            aria-selected={activeTab === tab.id}
            aria-controls="tab-panel-{tab.id}"
            id="tab-{tab.id}"
            onclick={() => switchTab(tab.id as typeof activeTab)}
            class="flex items-center gap-1.5 text-sm font-medium px-3 py-1.5 rounded-full transition-all duration-150 whitespace-nowrap btn-tactile"
            style={activeTab === tab.id
              ? 'background: rgba(232,164,58,0.12); color: var(--color-amber-400); border: 1px solid rgba(232,164,58,0.25);'
              : 'color: var(--text-tertiary); border: 1px solid transparent;'}
          >
            <tab.icon size={14} />
            {tab.label}
          </button>
        {/each}
      </div>
    </header>

    <!-- Content -->
    <div class="px-4 sm:px-8 py-4 sm:py-6">
      {#if syncError}
        <div
          class="p-3 rounded-xl text-sm mb-6"
          style="background: var(--error-muted); border: 1px solid rgba(239, 68, 68, 0.2); color: var(--error-light);"
          role="alert"
        >
          {syncError}
        </div>
      {/if}

      {#if isSyncing && albums.length === 0}
        <div role="status" aria-busy="true" aria-label="Syncing library">
          <p class="text-sm mb-6" style="color: var(--text-tertiary);">
            {syncProgressText || 'Syncing your library...'}
          </p>
          <div class="grid grid-cols-3 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6 gap-5">
            {#each Array.from({ length: 6 }) as _, i (i)}
              <div class="flex flex-col gap-2.5">
                <Skeleton
                  width="100%"
                  height="auto"
                  radius="var(--radius-lg)"
                  class="aspect-square"
                />
                <Skeleton width="70%" height="0.85rem" />
                <Skeleton width="50%" height="0.7rem" />
              </div>
            {/each}
          </div>
          <span class="sr-only">{syncProgressText || 'Syncing your library...'}</span>
        </div>
      {:else if activeTab === 'discover'}
        <div id="tab-panel-discover" role="tabpanel" aria-labelledby="tab-discover">
          {#if albums.length === 0}
            <EmptyState
              icon={Disc3}
              title="Your library is empty"
              description="Sync your Navidrome library to start listening."
            />
          {:else}
            <!-- Quick Play Row — first 6 albums -->
            <section class="mb-10 animate-fade-in">
              <div class="flex items-center justify-between mb-4">
                <h2
                  class="text-lg font-bold tracking-tight"
                  style="color: var(--text-primary); font-family: var(--font-heading); font-style: italic;"
                >
                  Recently Added
                </h2>
                <button
                  onclick={() => switchTab('albums')}
                  class="flex items-center gap-1 text-xs font-medium transition-colors btn-tactile"
                  style="color: var(--color-amber-400);"
                >
                  See All <ArrowRight size={12} />
                </button>
              </div>
              <div class="grid grid-cols-3 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6 gap-5">
                {#each albums.slice(0, 6) as album, i (album.id)}
                  <div class="animate-fade-in-up stagger-{i + 1}">
                    <AlbumCard {album} />
                  </div>
                {/each}
              </div>
            </section>

            <!-- Random albums from your library (not personalized) -->
            {#if randomAlbums.length > 0}
              <section class="mb-10 animate-fade-in">
                <div class="flex items-center justify-between mb-4">
                  <h2
                    class="text-lg font-bold tracking-tight"
                    style="color: var(--text-primary); font-family: var(--font-heading); font-style: italic;"
                  >
                    Random From Your Library
                  </h2>
                </div>
                <div class="grid grid-cols-3 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6 gap-5">
                  {#each randomAlbums as album, i (album.id)}
                    <div class="animate-fade-in-up stagger-{Math.min(i + 1, 8)}">
                      <AlbumCard {album} />
                    </div>
                  {/each}
                </div>
              </section>
            {/if}

            <!-- Artists from your library (alphabetical/local order, not ranked) -->
            {#if artists.length > 0}
              <section class="mb-10 animate-fade-in">
                <div class="flex items-center justify-between mb-4">
                  <h2
                    class="text-lg font-bold tracking-tight"
                    style="color: var(--text-primary); font-family: var(--font-heading); font-style: italic;"
                  >
                    Your Artists
                  </h2>
                  <button
                    onclick={() => switchTab('artists')}
                    class="flex items-center gap-1 text-xs font-medium transition-colors btn-tactile"
                    style="color: var(--color-amber-400);"
                  >
                    See All <ArrowRight size={12} />
                  </button>
                </div>
                <div class="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-6 gap-5">
                  {#each artists.slice(0, 6) as artist (artist.id)}
                    {@const coverUrl = getCoverArtUrl(auth, artist.cover_art, '300')}
                    <a
                      href="/artist/{artist.id}"
                      class="group relative block rounded-2xl overflow-hidden transition-all duration-200 no-underline hover:-translate-y-0.5 hover:shadow-md"
                      style="background: var(--color-surface-2); border: 1px solid rgba(255,255,255,0.06); will-change: transform;"
                    >
                      <div class="aspect-square relative overflow-hidden">
                        <Artwork
                          src={coverUrl}
                          alt={artist.name}
                          letterFallback={artist.name[0]?.toUpperCase()}
                          fadeIn={false}
                          className="w-full h-full transition-transform duration-300 group-hover:scale-[1.04]"
                        />
                      </div>
                      <div class="p-3">
                        <p
                          class="text-sm font-semibold truncate"
                          style="color: var(--text-primary);"
                        >
                          {artist.name}
                        </p>
                        {#if artist.album_count}
                          <p class="text-xs mt-0.5" style="color: var(--text-tertiary);">
                            {artist.album_count}
                            {artist.album_count === 1 ? 'album' : 'albums'}
                          </p>
                        {/if}
                      </div>
                    </a>
                  {/each}
                </div>
              </section>
            {/if}

            <!-- Starred Favorites -->
            {#if starredAlbums.length > 0}
              <section class="mb-10 animate-fade-in">
                <div class="flex items-center justify-between mb-4">
                  <h2
                    class="text-lg font-bold tracking-tight"
                    style="color: var(--text-primary); font-family: var(--font-heading); font-style: italic;"
                  >
                    Favorites
                  </h2>
                  <button
                    onclick={() => switchTab('starred')}
                    class="flex items-center gap-1 text-xs font-medium transition-colors btn-tactile"
                    style="color: var(--color-amber-400);"
                  >
                    See All <ArrowRight size={12} />
                  </button>
                </div>
                <div class="grid grid-cols-3 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6 gap-5">
                  {#each starredAlbums.slice(0, 6) as album (album.id)}
                    <AlbumCard {album} />
                  {/each}
                </div>
              </section>
            {/if}

            <!-- Starred Tracks -->
            {#if starredTracks.length > 0}
              <section class="mb-10 animate-fade-in">
                <h2
                  class="text-lg font-bold tracking-tight mb-4"
                  style="color: var(--text-primary);"
                >
                  Favorite Songs
                </h2>
                <div class="rounded-xl overflow-hidden" style="background: var(--color-surface-2);">
                  {#each starredTracks.slice(0, 5) as track, i (track.id)}
                    <TrackRowComponent {track} index={i} queue={starredTracks} />
                  {/each}
                </div>
              </section>
            {/if}
          {/if}
        </div>
      {:else if activeTab === 'albums'}
        <div id="tab-panel-albums" role="tabpanel" aria-labelledby="tab-albums">
          {#if albums.length === 0}
            <EmptyState
              icon={Disc3}
              title="No albums found"
              description="Sync your Navidrome library to populate your collection."
            />
          {:else}
            <div class="grid grid-cols-3 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6 gap-5">
              {#each albums as album, i (album.id)}
                <div class="animate-fade-in-up" style="animation-delay: {Math.min(i * 20, 300)}ms;">
                  <AlbumCard {album} />
                </div>
              {/each}
            </div>
            {#if !albumsExhausted}
              <div
                bind:this={albumsSentinel}
                class="h-px w-full"
                role="presentation"
                aria-hidden="true"
              ></div>
              {#if albumsLoading}
                <div class="flex justify-center py-6" role="status" aria-live="polite">
                  <div
                    class="w-6 h-6 border-2 rounded-full animate-spin"
                    style="border-color: rgba(255,255,255,0.15); border-top-color: var(--accent);"
                  ></div>
                  <span class="sr-only">Loading more albums…</span>
                </div>
              {/if}
            {/if}
          {/if}
        </div>
      {:else if activeTab === 'artists'}
        <div id="tab-panel-artists" role="tabpanel" aria-labelledby="tab-artists">
          {#if artists.length === 0}
            <EmptyState
              icon={Users}
              title="No artists found"
              description="Sync your Navidrome library to see your artists."
            />
          {:else}
            <div class="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 gap-5">
              {#each artists as artist (artist.id)}
                {@const coverUrl = getCoverArtUrl(auth, artist.cover_art, '300')}
                <a
                  href="/artist/{artist.id}"
                  class="group relative block rounded-2xl overflow-hidden transition-all duration-200 no-underline"
                  style="background: var(--color-surface-2);"
                >
                  <div class="aspect-square relative">
                    <Artwork
                      src={coverUrl}
                      alt={artist.name}
                      letterFallback={artist.name[0]?.toUpperCase()}
                      fadeIn={false}
                      className="w-full h-full"
                    />
                  </div>
                  <div class="p-3">
                    <p class="text-sm font-semibold truncate" style="color: var(--text-primary);">
                      {artist.name}
                    </p>
                    {#if artist.album_count}
                      <p class="text-xs mt-0.5" style="color: var(--text-tertiary);">
                        {artist.album_count}
                        {artist.album_count === 1 ? 'album' : 'albums'}
                      </p>
                    {/if}
                  </div>
                </a>
              {/each}
            </div>
          {/if}
        </div>
      {:else if activeTab === 'starred'}
        <div id="tab-panel-starred" role="tabpanel" aria-labelledby="tab-starred">
          {#if starredAlbums.length === 0 && starredArtists.length === 0 && starredTracks.length === 0}
            <EmptyState
              icon={Heart}
              title="Nothing starred yet"
              description="Tap the heart icon on any album, artist, or track to star it."
            />
          {:else}
            {#if starredAlbums.length > 0}
              <section class="mb-10">
                <h2
                  class="text-lg font-bold tracking-tight mb-4"
                  style="color: var(--text-primary);"
                >
                  Starred Albums
                </h2>
                <div class="grid grid-cols-3 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6 gap-5">
                  {#each starredAlbums as album (album.id)}
                    <AlbumCard {album} />
                  {/each}
                </div>
              </section>
            {/if}

            {#if starredArtists.length > 0}
              <section class="mb-10">
                <h2
                  class="text-lg font-bold tracking-tight mb-4"
                  style="color: var(--text-primary);"
                >
                  Starred Artists
                </h2>
                <div class="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 gap-5">
                  {#each starredArtists as artist (artist.id)}
                    {@const coverUrl = getCoverArtUrl(auth, artist.cover_art, '300')}
                    <a
                      href="/artist/{artist.id}"
                      class="group relative block rounded-2xl overflow-hidden transition-all duration-200 no-underline"
                      style="background: var(--color-surface-2);"
                    >
                      <div class="aspect-square relative">
                        <Artwork
                          src={coverUrl}
                          alt={artist.name}
                          letterFallback={artist.name[0]?.toUpperCase()}
                          fadeIn={false}
                          className="w-full h-full"
                        />
                      </div>
                      <div class="p-3">
                        <p
                          class="text-sm font-semibold truncate"
                          style="color: var(--text-primary);"
                        >
                          {artist.name}
                        </p>
                      </div>
                    </a>
                  {/each}
                </div>
              </section>
            {/if}

            {#if starredTracks.length > 0}
              <section class="mb-10">
                <h2
                  class="text-lg font-bold tracking-tight mb-4"
                  style="color: var(--text-primary);"
                >
                  Starred Tracks
                </h2>
                <div class="rounded-xl overflow-hidden" style="background: var(--color-surface-2);">
                  {#each starredTracks as track, i (track.id)}
                    <TrackRowComponent {track} index={i} queue={starredTracks} />
                  {/each}
                </div>
              </section>
            {/if}
          {/if}
        </div>
      {/if}
    </div>
  </div>
{/if}
