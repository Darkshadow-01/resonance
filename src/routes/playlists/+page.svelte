<script lang="ts">
  import { auth } from '$lib/stores/auth.svelte';
  import { onMount } from 'svelte';
  import { triggerSync } from '$lib/services/sync';
  import { getPlaylists } from '$lib/services/queries';
  import type { PlaylistRow } from '$lib/services/types';
  import { handleError } from '$lib/services/error';
  import { formatDuration } from '$lib/utils/format';
  import { ListMusic, Music, Clock, RefreshCw } from '@lucide/svelte';

  let playlists: PlaylistRow[] = $state([]);
  let isLoading = $state(true);
  let isSyncing = $state(false);

  async function loadPlaylists() {
    try {
      playlists = await getPlaylists();
    } catch (e: unknown) {
      console.error(handleError(e));
    } finally {
      isLoading = false;
    }
  }

  async function sync() {
    if (!auth.serverUrl || !auth.username || !auth.token || !auth.salt) return;
    isSyncing = true;
    try {
      await triggerSync();
      await loadPlaylists();
    } catch (e: unknown) {
      console.error(handleError(e));
    } finally {
      isSyncing = false;
    }
  }

  onMount(loadPlaylists);
</script>

<div class="p-6 max-w-5xl mx-auto">
  <div class="flex items-center justify-between mb-8">
    <h1 class="text-2xl font-bold tracking-tight">Playlists</h1>
    <button
      onclick={sync}
      disabled={isSyncing}
      class="flex items-center gap-2 text-xs text-zinc-400 hover:text-white px-3 py-1.5 rounded-lg border border-zinc-800 hover:border-zinc-600 transition-colors disabled:opacity-50"
    >
      <RefreshCw size={14} class={isSyncing ? 'animate-spin' : ''} />
      {isSyncing ? 'Syncing...' : 'Sync'}
    </button>
  </div>

  {#if isLoading}
    <div class="flex justify-center py-24">
      <div class="w-8 h-8 border-2 border-white/30 border-t-white rounded-full animate-spin"></div>
    </div>
  {:else if playlists.length === 0}
    <div class="flex flex-col items-center justify-center py-24 text-zinc-600">
      <ListMusic size={48} class="mb-4" />
      <p class="text-lg">No playlists found</p>
      <p class="text-sm mt-1">Create playlists in Navidrome to see them here</p>
    </div>
  {:else}
    <div class="flex flex-col gap-1">
      {#each playlists as playlist (playlist.id)}
        <a
          href="/playlist/{playlist.id}"
          class="flex items-center gap-4 p-4 rounded-xl hover:bg-zinc-800/50 transition-colors group"
        >
          <div class="w-14 h-14 rounded-lg bg-zinc-800 flex items-center justify-center shrink-0">
            {#if playlist.cover_art}
              <Music size={20} class="text-zinc-500" />
            {:else}
              <ListMusic size={20} class="text-zinc-500" />
            {/if}
          </div>
          <div class="flex-1 min-w-0">
            <p class="text-sm font-medium text-white truncate">{playlist.name}</p>
            <div class="flex items-center gap-2 text-xs text-zinc-500">
              {#if playlist.song_count}
                <span>{playlist.song_count} tracks</span>
              {/if}
              {#if playlist.duration}
                <span>·</span>
                <span class="flex items-center gap-1"
                  ><Clock size={10} />{formatDuration(playlist.duration, 'long')}</span
                >
              {/if}
              {#if playlist.comment}
                <span>·</span>
                <span class="truncate">{playlist.comment}</span>
              {/if}
            </div>
          </div>
        </a>
      {/each}
    </div>
  {/if}
</div>
