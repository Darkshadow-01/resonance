<script lang="ts">
  import { onMount } from 'svelte';
  import { runSync } from '$lib/services/sync-orchestrator';
  import { getPlaylists } from '$lib/services/queries';
  import type { PlaylistRow } from '$lib/services/types';
  import { formatDuration } from '$lib/utils/format';
  import { ListMusic, Music, Clock, RefreshCw } from '@lucide/svelte';

  let playlists: PlaylistRow[] = $state([]);
  let isLoading = $state(true);
  let isSyncing = $state(false);

  async function loadPlaylists() {
    try {
      playlists = await getPlaylists();
    } catch (e: unknown) {
      console.error(e instanceof Error ? e.message : String(e));
    } finally {
      isLoading = false;
    }
  }

  async function sync() {
    isSyncing = true;
    try {
      await runSync({ onSuccess: loadPlaylists });
    } finally {
      isSyncing = false;
    }
  }

  onMount(loadPlaylists);
</script>

<div class="p-6 max-w-5xl mx-auto">
  <div class="flex items-center justify-between mb-8">
    <h1 class="text-2xl font-bold tracking-tight" style="color: var(--text-primary);">Playlists</h1>
    <button
      onclick={sync}
      disabled={isSyncing}
      class="flex items-center gap-2 text-xs px-3 py-1.5 rounded-lg transition-colors disabled:opacity-50"
      style="color: var(--text-secondary); border: 1px solid var(--border);"
    >
      <RefreshCw size={14} class={isSyncing ? 'animate-spin' : ''} />
      {isSyncing ? 'Syncing...' : 'Sync'}
    </button>
  </div>

  {#if isLoading}
    <div class="flex justify-center py-24">
      <div
        class="w-8 h-8 border-2 rounded-full animate-spin"
        style="border-color: rgba(255,255,255,0.3); border-top-color: var(--color-white);"
      ></div>
    </div>
  {:else if playlists.length === 0}
    <div class="flex flex-col items-center justify-center py-24" style="color: var(--text-muted);">
      <ListMusic size={48} class="mb-4" />
      <p class="text-lg">No playlists found</p>
      <p class="text-sm mt-1">Create playlists in Navidrome to see them here</p>
    </div>
  {:else}
    <div class="flex flex-col gap-1">
      {#each playlists as playlist (playlist.id)}
        <a
          href="/playlist/{playlist.id}"
          class="flex items-center gap-4 p-4 rounded-xl transition-colors group"
          style="background: transparent;"
          onmouseenter={(e) => (e.currentTarget.style.background = 'var(--track-row-bg-hover)')}
          onmouseleave={(e) => (e.currentTarget.style.background = 'transparent')}
        >
          <div
            class="w-14 h-14 rounded-lg flex items-center justify-center shrink-0"
            style="background: var(--bg-elevated);"
          >
            {#if playlist.cover_art}
              <Music size={20} style="color: var(--text-tertiary);" />
            {:else}
              <ListMusic size={20} style="color: var(--text-tertiary);" />
            {/if}
          </div>
          <div class="flex-1 min-w-0">
            <p class="text-sm font-medium truncate" style="color: var(--text-primary);">
              {playlist.name}
            </p>
            <div class="flex items-center gap-2 text-xs" style="color: var(--text-tertiary);">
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
