<script lang="ts">
  import { auth } from '$lib/stores/auth.svelte';
  import { triggerSync } from '$lib/services/sync';
  import { getAllAlbums, getAllArtists, getStarred } from '$lib/services/queries';
  import type { AlbumRow, ArtistRow as ArtistRowData, TrackRow } from '$lib/services/types';
  import { handleError } from '$lib/services/error';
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

      // Generate random albums for discovery
      const shuffled = [...albums].sort(() => Math.random() - 0.5);
      randomAlbums = shuffled.slice(0, 12);

      if (albums.length === 0 && artists.length === 0) {
        await sync();
      }
    } catch (e: unknown) {
      console.error('Failed to load library:', handleError(e));
    }
  }

  async function loadStarred() {
    try {
      const starred = await getStarred();
      starredAlbums = starred.albums;
      starredArtists = starred.artists;
      starredTracks = starred.tracks;
    } catch (e: unknown) {
      console.error('Failed to load starred:', handleError(e));
    }
  }

  async function sync() {
    if (!auth.serverUrl || !auth.username || !auth.token || !auth.salt) return;
    isSyncing = true;
    syncError = '';
    try {
      await triggerSync();
      albums = await getAllAlbums();
      artists = await getAllArtists();
      await loadStarred();
    } catch (e: unknown) {
      const err = handleError(e);
      syncError = err.message || 'Sync failed';
    } finally {
      isSyncing = false;
    }
  }
</script>

{#if !auth.isInitialized}
  <div class="min-h-screen flex items-center justify-center">
    <div class="w-8 h-8 border-2 border-white/30 border-t-white rounded-full animate-spin"></div>
  </div>
{:else if auth.isAuthenticated}
  <div class="p-6">
    <!-- Header -->
    <div class="flex items-center justify-between mb-6">
      <div class="flex items-center gap-4">
        <div class="flex gap-1">
          <button
            onclick={() => (activeTab = 'discover')}
            class="flex items-center gap-1.5 text-sm font-medium px-3 py-1.5 rounded-lg transition-colors {activeTab ===
            'discover'
              ? 'bg-zinc-800 text-white'
              : 'text-zinc-500 hover:text-zinc-300'}"
          >
            <Sparkles size={14} />
            Discover
          </button>
          <button
            onclick={() => (activeTab = 'albums')}
            class="text-sm font-medium px-3 py-1.5 rounded-lg transition-colors {activeTab ===
            'albums'
              ? 'bg-zinc-800 text-white'
              : 'text-zinc-500 hover:text-zinc-300'}"
          >
            Albums ({albums.length})
          </button>
          <button
            onclick={() => (activeTab = 'artists')}
            class="text-sm font-medium px-3 py-1.5 rounded-lg transition-colors {activeTab ===
            'artists'
              ? 'bg-zinc-800 text-white'
              : 'text-zinc-500 hover:text-zinc-300'}"
          >
            Artists ({artists.length})
          </button>
          <button
            onclick={() => (activeTab = 'starred')}
            class="flex items-center gap-1.5 text-sm font-medium px-3 py-1.5 rounded-lg transition-colors {activeTab ===
            'starred'
              ? 'bg-zinc-800 text-white'
              : 'text-zinc-500 hover:text-zinc-300'}"
          >
            <Heart size={14} />
            Starred
          </button>
        </div>
      </div>
      <button
        onclick={sync}
        disabled={isSyncing}
        class="flex items-center gap-2 text-xs text-zinc-400 hover:text-white px-3 py-1.5 rounded-lg border border-zinc-800 hover:border-zinc-600 transition-colors disabled:opacity-50"
      >
        <RefreshCw size={14} class={isSyncing ? 'animate-spin' : ''} />
        {isSyncing ? syncProgressText || 'Syncing...' : 'Sync'}
      </button>
    </div>

    {#if syncError}
      <div class="bg-red-500/10 border border-red-500/50 text-red-400 p-3 rounded-lg text-sm mb-4">
        {syncError}
      </div>
    {/if}

    {#if isSyncing && albums.length === 0}
      <div class="flex flex-col items-center justify-center py-24 text-zinc-500">
        <div
          class="w-10 h-10 border-2 border-zinc-700 border-t-white rounded-full animate-spin mb-4"
        ></div>
        <p class="text-sm">{syncProgressText || 'Syncing your library...'}</p>
      </div>
    {:else if activeTab === 'discover'}
      {#if albums.length === 0}
        <p class="text-zinc-500 text-center py-24">No albums found. Try syncing.</p>
      {:else}
        <!-- Recently Added -->
        <section class="mb-10">
          <h2 class="text-sm font-semibold text-zinc-400 uppercase tracking-wider mb-4">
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
            <h2 class="text-sm font-semibold text-zinc-400 uppercase tracking-wider mb-4">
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
            <h2 class="text-sm font-semibold text-zinc-400 uppercase tracking-wider mb-4">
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
        <p class="text-zinc-500 text-center py-24">No albums found. Try syncing.</p>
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
        <p class="text-zinc-500 text-center py-24">No artists found. Try syncing.</p>
      {:else}
        <div class="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-1">
          {#each artists as artist (artist.id)}
            <ArtistRow {artist} />
          {/each}
        </div>
      {/if}
    {:else if activeTab === 'starred'}
      {#if starredAlbums.length === 0 && starredArtists.length === 0 && starredTracks.length === 0}
        <div class="flex flex-col items-center justify-center py-24 text-zinc-600">
          <Heart size={48} class="mb-4" />
          <p class="text-lg">No starred items yet</p>
          <p class="text-sm mt-1">Tap the heart icon on any album, artist, or track</p>
        </div>
      {:else}
        {#if starredAlbums.length > 0}
          <section class="mb-8">
            <h2 class="text-xs font-semibold text-zinc-400 uppercase tracking-wider mb-3">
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
            <h2 class="text-xs font-semibold text-zinc-400 uppercase tracking-wider mb-3">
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
            <h2 class="text-xs font-semibold text-zinc-400 uppercase tracking-wider mb-3">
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
