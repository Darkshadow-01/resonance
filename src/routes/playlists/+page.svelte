<script lang="ts">
  import { onMount } from 'svelte';
  import { runSync } from '$lib/services/sync';
  import { getPlaylists } from '$lib/services/queries';
  import type { PlaylistRow } from '$lib/services/types';
  import { formatDuration } from '$lib/utils/format';
  import { ListMusic, Music, Clock, RefreshCw } from '@lucide/svelte';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';
  import Skeleton from '$lib/components/Common/Skeleton.svelte';
  import Heading from '$lib/components/Common/Heading.svelte';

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
    <Heading level={1} class="text-2xl">Playlists</Heading>
    <button
      onclick={sync}
      disabled={isSyncing}
      class="btn btn-secondary btn-sm"
    >
      <RefreshCw size={14} class={isSyncing ? 'animate-spin' : ''} />
      {isSyncing ? 'Syncing...' : 'Sync'}
    </button>
  </div>

  {#if isLoading}
    <div class="flex flex-col gap-3" role="status" aria-busy="true" aria-label="Loading playlists">
      {#each Array.from({ length: 8 }) as _, i (i)}
        <div class="flex items-center gap-4 p-4 rounded-xl">
          <Skeleton width="3.5rem" height="3.5rem" radius="var(--radius-lg)" />
          <div class="flex flex-col gap-2 flex-1">
            <Skeleton width="40%" height="0.9rem" />
            <Skeleton width="25%" height="0.7rem" />
          </div>
        </div>
      {/each}
      <span class="sr-only">Loading playlists...</span>
    </div>
  {:else if playlists.length === 0}
    <EmptyState
      icon={ListMusic}
      title="No playlists found"
      description="Create playlists in Navidrome to see them here."
    />
  {:else}
    <div class="flex flex-col gap-1">
      {#each playlists as playlist (playlist.id)}
        <a
          href="/playlist/{playlist.id}"
          class="flex items-center gap-4 p-4 rounded-xl transition-colors group hover:bg-[var(--track-row-bg-hover)]"
          style="background: transparent;"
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
