<script lang="ts">
  import { onMount } from 'svelte';
  import { runSync } from '$lib/services/sync';
  import { getPlaylists } from '$lib/services/queries';
  import { createPlaylist } from '$lib/services/playlists';
  import type { PlaylistRow } from '$lib/services/types';
  import { formatDuration } from '$lib/utils/format';
  import { ListMusic, Music, Clock, RefreshCw, Plus } from '@lucide/svelte';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';
  import Skeleton from '$lib/components/Common/Skeleton.svelte';
  import Heading from '$lib/components/Common/Heading.svelte';
  import { toast } from '$lib/stores/toast.svelte';

  let playlists: PlaylistRow[] = $state([]);
  let isLoading = $state(true);
  let isSyncing = $state(false);
  let showCreate = $state(false);
  let newName = $state('');
  let isCreating = $state(false);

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

  async function submitCreate() {
    const name = newName.trim();
    if (!name || isCreating) return;
    isCreating = true;
    try {
      await createPlaylist(name);
      newName = '';
      showCreate = false;
      await loadPlaylists();
      toast.showToast({ type: 'success', title: 'Playlist created', message: name });
    } catch (e: unknown) {
      toast.showToast({
        type: 'error',
        title: 'Create failed',
        message: e instanceof Error ? e.message : 'Could not create playlist',
      });
    } finally {
      isCreating = false;
    }
  }

  onMount(loadPlaylists);
</script>

<div class="p-6 max-w-5xl mx-auto">
  <div class="flex items-center justify-between mb-8">
    <Heading level={1} class="text-2xl">Playlists</Heading>
    <div class="flex items-center gap-2">
      <button onclick={() => (showCreate = !showCreate)} class="btn btn-primary btn-sm">
        <Plus size={14} />
        New
      </button>
      <button onclick={sync} disabled={isSyncing} class="btn btn-secondary btn-sm">
        <RefreshCw size={14} class={isSyncing ? 'animate-spin' : ''} />
        {isSyncing ? 'Syncing...' : 'Sync'}
      </button>
    </div>
  </div>

  {#if showCreate}
    <form
      class="flex gap-2 mb-6 max-w-lg"
      onsubmit={(e) => {
        e.preventDefault();
        void submitCreate();
      }}
    >
      <input
        type="text"
        bind:value={newName}
        placeholder="Playlist name"
        class="flex-1 rounded-lg px-3 py-2 text-sm"
        style="background: var(--color-surface-2); border: 1px solid var(--border); color: var(--input-text);"
        aria-label="New playlist name"
        disabled={isCreating}
      />
      <button type="submit" class="btn btn-primary btn-sm" disabled={isCreating || !newName.trim()}>
        {isCreating ? 'Creating…' : 'Create'}
      </button>
    </form>
  {/if}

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
      description="Create a playlist or sync your library."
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
