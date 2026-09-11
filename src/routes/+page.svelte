<script lang="ts">
  import { auth } from '$lib/stores/auth.svelte';
  import { runSync } from '$lib/services/sync-orchestrator';
  import { getAllAlbums, getAllArtists, getStarred } from '$lib/services/queries';
  import type { AlbumRow, ArtistRow as ArtistRowData, TrackRow } from '$lib/services/types';
  import { listen } from '@tauri-apps/api/event';
  import AlbumCard from '$lib/components/Library/AlbumCard.svelte';
  import ArtistRow from '$lib/components/Library/ArtistRow.svelte';
  import TrackRowComponent from '$lib/components/Library/TrackRow.svelte';
  import { RefreshCw, Heart, Sparkles } from '@lucide/svelte';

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
      albums = await getAllAlbums();
      artists = await getAllArtists();
      await loadStarred();

      const shuffled = [...albums].sort(() => Math.random() - 0.5);
      randomAlbums = shuffled.slice(0, 12);

      if (albums.length === 0 && artists.length === 0) {
        await sync();
      }
    } catch (e: unknown) {
      console.error('Failed to load library:', e instanceof Error ? e.message : String(e));
    }
  }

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
          albums = await getAllAlbums();
          artists = await getAllArtists();
          await loadStarred();
        },
        onError: (msg) => {
          syncError = msg;
        },
      });
    } finally {
      isSyncing = false;
    }
  }

  function tabStyle(active: boolean) {
    return active
      ? 'background: var(--bg-elevated); color: var(--text-primary);'
      : 'color: var(--text-tertiary);';
  }
</script>

{#if !auth.isInitialized}
  <div class="min-h-screen flex items-center justify-center">
    <div
      class="w-8 h-8 border-2 rounded-full animate-spin"
      style="border-color: rgba(255,255,255,0.3); border-top-color: var(--color-white);"
    ></div>
  </div>
{:else if auth.isAuthenticated}
  <div class="p-6">
    <!-- Header -->
    <div class="flex items-center justify-between mb-6">
      <div class="flex items-center gap-4">
        <div class="flex gap-1">
          <button
            onclick={() => (activeTab = 'discover')}
            class="flex items-center gap-1.5 text-sm font-medium px-3 py-1.5 rounded-lg transition-colors"
            style={tabStyle(activeTab === 'discover')}
          >
            <Sparkles size={14} />
            Discover
          </button>
          <button
            onclick={() => (activeTab = 'albums')}
            class="text-sm font-medium px-3 py-1.5 rounded-lg transition-colors"
            style={tabStyle(activeTab === 'albums')}
          >
            Albums ({albums.length})
          </button>
          <button
            onclick={() => (activeTab = 'artists')}
            class="text-sm font-medium px-3 py-1.5 rounded-lg transition-colors"
            style={tabStyle(activeTab === 'artists')}
          >
            Artists ({artists.length})
          </button>
          <button
            onclick={() => (activeTab = 'starred')}
            class="flex items-center gap-1.5 text-sm font-medium px-3 py-1.5 rounded-lg transition-colors"
            style={tabStyle(activeTab === 'starred')}
          >
            <Heart size={14} />
            Starred
          </button>
        </div>
      </div>
      <button
        onclick={sync}
        disabled={isSyncing}
        class="flex items-center gap-2 text-xs px-3 py-1.5 rounded-lg transition-colors disabled:opacity-50"
        style="color: var(--text-secondary); border: 1px solid var(--border);"
      >
        <RefreshCw size={14} class={isSyncing ? 'animate-spin' : ''} />
        {isSyncing ? syncProgressText || 'Syncing...' : 'Sync'}
      </button>
    </div>

    {#if syncError}
      <div
        class="p-3 rounded-lg text-sm mb-4"
        style="background: var(--error-muted); border: 1px solid var(--error); color: var(--error-light);"
      >
        {syncError}
      </div>
    {/if}

    {#if isSyncing && albums.length === 0}
      <div
        class="flex flex-col items-center justify-center py-24"
        style="color: var(--text-tertiary);"
      >
        <div
          class="w-10 h-10 border-2 rounded-full animate-spin mb-4"
          style="border-color: var(--border-strong); border-top-color: var(--color-white);"
        ></div>
        <p class="text-sm">{syncProgressText || 'Syncing your library...'}</p>
      </div>
    {:else if activeTab === 'discover'}
      {#if albums.length === 0}
        <p class="text-center py-24" style="color: var(--text-tertiary);">
          No albums found. Try syncing.
        </p>
      {:else}
        <!-- Recently Added -->
        <section class="mb-10">
          <h2
            class="text-sm font-semibold uppercase tracking-wider mb-4"
            style="color: var(--text-secondary);"
          >
            Recently Added
          </h2>
          <div
            class="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 gap-4"
          >
            {#each albums.slice(0, 12) as album (album.id)}
              <AlbumCard {album} />
            {/each}
          </div>
        </section>

        <!-- Random / Discovery -->
        {#if randomAlbums.length > 0}
          <section class="mb-10">
            <h2
              class="text-sm font-semibold uppercase tracking-wider mb-4"
              style="color: var(--text-secondary);"
            >
              For You
            </h2>
            <div
              class="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 gap-4"
            >
              {#each randomAlbums as album (album.id)}
                <AlbumCard {album} />
              {/each}
            </div>
          </section>
        {/if}

        <!-- Starred highlight -->
        {#if starredAlbums.length > 0}
          <section>
            <h2
              class="text-sm font-semibold uppercase tracking-wider mb-4"
              style="color: var(--text-secondary);"
            >
              Your Favorites
            </h2>
            <div
              class="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 gap-4"
            >
              {#each starredAlbums.slice(0, 6) as album (album.id)}
                <AlbumCard {album} />
              {/each}
            </div>
          </section>
        {/if}
      {/if}
    {:else if activeTab === 'albums'}
      {#if albums.length === 0}
        <p class="text-center py-24" style="color: var(--text-tertiary);">
          No albums found. Try syncing.
        </p>
      {:else}
        <div
          class="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 gap-4"
        >
          {#each albums as album (album.id)}
            <AlbumCard {album} />
          {/each}
        </div>
      {/if}
    {:else if activeTab === 'artists'}
      {#if artists.length === 0}
        <p class="text-center py-24" style="color: var(--text-tertiary);">
          No artists found. Try syncing.
        </p>
      {:else}
        <div class="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-1">
          {#each artists as artist (artist.id)}
            <ArtistRow {artist} />
          {/each}
        </div>
      {/if}
    {:else if activeTab === 'starred'}
      {#if starredAlbums.length === 0 && starredArtists.length === 0 && starredTracks.length === 0}
        <div
          class="flex flex-col items-center justify-center py-24"
          style="color: var(--text-muted);"
        >
          <Heart size={48} class="mb-4" />
          <p class="text-lg">No starred items yet</p>
          <p class="text-sm mt-1">Tap the heart icon on any album, artist, or track</p>
        </div>
      {:else}
        {#if starredAlbums.length > 0}
          <section class="mb-8">
            <h2
              class="text-xs font-semibold uppercase tracking-wider mb-3"
              style="color: var(--text-secondary);"
            >
              Starred Albums ({starredAlbums.length})
            </h2>
            <div
              class="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 gap-4"
            >
              {#each starredAlbums as album (album.id)}
                <AlbumCard {album} />
              {/each}
            </div>
          </section>
        {/if}
        {#if starredArtists.length > 0}
          <section class="mb-8">
            <h2
              class="text-xs font-semibold uppercase tracking-wider mb-3"
              style="color: var(--text-secondary);"
            >
              Starred Artists ({starredArtists.length})
            </h2>
            <div class="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-1">
              {#each starredArtists as artist (artist.id)}
                <ArtistRow {artist} />
              {/each}
            </div>
          </section>
        {/if}
        {#if starredTracks.length > 0}
          <section>
            <h2
              class="text-xs font-semibold uppercase tracking-wider mb-3"
              style="color: var(--text-secondary);"
            >
              Starred Tracks ({starredTracks.length})
            </h2>
            <div class="flex flex-col gap-0.5">
              {#each starredTracks as track (track.id)}
                <TrackRowComponent {track} queue={starredTracks} />
              {/each}
            </div>
          </section>
        {/if}
      {/if}
    {/if}
  </div>
{/if}
