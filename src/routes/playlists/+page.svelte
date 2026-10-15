<script lang="ts">
  import { onMount } from 'svelte';
  import { runSync } from '$lib/services/sync';
  import { getPlaylists } from '$lib/services/queries';
  import { createPlaylist } from '$lib/services/playlists';
  import type { PlaylistRow } from '$lib/services/types';
  import { formatDuration } from '$lib/utils/format';
  import { ListMusic, Clock, RefreshCw, Plus } from '@lucide/svelte';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';
  import Skeleton from '$lib/components/Common/Skeleton.svelte';
  import Heading from '$lib/components/Common/Heading.svelte';
  import SmartBadge from '$lib/components/Common/SmartBadge.svelte';
  import { toast } from '$lib/stores/toast.svelte';
  import { auth } from '$lib/stores/auth.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import CommandPalette from '$lib/components/CommandPalette/CommandPalette.svelte';
  import SortControl from '$lib/components/Controls/SortControl.svelte';
  import { PLAYLIST_SORT_OPTIONS, PLAYLIST_SORT_DEFAULT } from '$lib/services/sort';
  import type { SortChoice, SortDirection } from '$lib/services/sort';
  import { getSortChoice, setSortChoice } from '$lib/services/sortPrefs';

  let playlists: PlaylistRow[] = $state([]);
  let isLoading = $state(true);
  let isSyncing = $state(false);
  let showCreate = $state(false);
  let newName = $state('');
  let isCreating = $state(false);

  // --- Sort (ticket 31): SQL-backed via get_playlists sort args, persisted
  // per surface; a change re-fetches instead of re-sorting loaded rows.
  let playlistSort = $state<SortChoice>(
    getSortChoice(
      'playlists',
      PLAYLIST_SORT_DEFAULT,
      PLAYLIST_SORT_OPTIONS.map((o) => o.value),
    ),
  );

  function onPlaylistSort(key: string, dir: SortDirection) {
    playlistSort = { key, dir };
    setSortChoice('playlists', playlistSort);
    void loadPlaylists();
  }

  async function loadPlaylists() {
    try {
      playlists = await getPlaylists(playlistSort);
    } catch (e: unknown) {
      console.error('Failed to load playlists:', sanitizeErrorMessage(e));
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
      const applied = await createPlaylist(name);
      newName = '';
      showCreate = false;
      if (applied) {
        await loadPlaylists();
        toast.showToast({ type: 'success', title: 'Playlist created', message: name });
      }
      // Queued create: it appears after the next refresh.
    } catch (e: unknown) {
      toast.showToast({
        type: 'error',
        title: 'Create failed',
        message: sanitizeErrorMessage(e, 'Could not create playlist'),
      });
    } finally {
      isCreating = false;
    }
  }

  onMount(loadPlaylists);
</script>

<div class="p-6 max-w-5xl mx-auto">
  <div class="flex items-center justify-between mb-8">
    <Heading level={1}>Playlists</Heading>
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
        class="flex-1 rounded-lg px-3 py-3 text-sm"
        style="background: var(--color-surface-2); border: var(--border-w) solid var(--border); color: var(--input-text);"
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
      action={{ label: 'Create playlist', onclick: () => (showCreate = true) }}
      secondaryAction={{ label: 'Sync', onclick: sync }}
    />
  {:else}
    <div class="mb-4 flex flex-wrap items-center justify-end gap-3">
      <SortControl
        options={PLAYLIST_SORT_OPTIONS}
        value={playlistSort.key}
        direction={playlistSort.dir}
        label="Sort playlists"
        defaultValue={PLAYLIST_SORT_DEFAULT.key}
        defaultDirection={PLAYLIST_SORT_DEFAULT.dir}
        disabled={isSyncing}
        onchange={onPlaylistSort}
      />
    </div>
    <div class="flex flex-col gap-1">
      {#each playlists as playlist (playlist.id)}
        <a
          href="/playlist/{playlist.id}"
          class="bg-transparent flex items-center gap-4 p-4 rounded-xl transition-colors group hover:bg-[var(--track-row-bg-hover)]"
        >
          <div class="w-14 h-14 rounded-lg shrink-0" aria-hidden="true">
            {#if playlist.cover_art}
              {@const coverUrl = getCoverArtUrl(auth, playlist.cover_art, '100')}
              <Artwork
                src={coverUrl}
                alt=""
                fallbackIcon={ListMusic}
                fadeIn={false}
                className="w-full h-full rounded-lg"
              />
            {:else}
              <div
                class="w-full h-full rounded-lg flex items-center justify-center"
                style="background: var(--bg-elevated);"
              >
                <ListMusic size={20} style="color: var(--text-tertiary);" />
              </div>
            {/if}
          </div>
          <div class="flex-1 min-w-0">
            <!-- Ticket 36: a server-owned (smart) playlist is marked so the
                 read-only detail page is never a surprise. -->
            <div class="flex items-center gap-2 min-w-0">
              <p class="text-sm font-medium truncate" style="color: var(--text-primary);">
                {playlist.name}
              </p>
              {#if playlist.smart}
                <SmartBadge />
              {/if}
            </div>
            <!-- Flex row, single line: every fixed fragment is `shrink-0`
                 and only the comment may give. Without that, the comment's
                 `truncate` (white-space: nowrap) keeps min-width:auto at its
                 FULL text width as a flex item, so it outbids the count for
                 space — the count span collapses to its min-content ("3" /
                 "tracks" on separate lines), which is exactly how the meta
                 line used to orphan its number at 390px. `min-w-0` on the
                 comment is the counterpart: it lets truncate do its job. -->
            <div class="flex items-center gap-2 meta" style="color: var(--text-tertiary);">
              {#if playlist.song_count}
                <span class="shrink-0 whitespace-nowrap">{playlist.song_count} tracks</span>
              {/if}
              {#if playlist.duration}
                <span class="shrink-0">·</span>
                <span class="flex items-center gap-1 shrink-0 whitespace-nowrap"
                  ><Clock size={10} />{formatDuration(playlist.duration, 'long')}</span
                >
              {/if}
              {#if playlist.comment}
                <span class="shrink-0">·</span>
                <span class="truncate min-w-0">{playlist.comment}</span>
              {/if}
            </div>
          </div>
        </a>
      {/each}
    </div>
  {/if}
</div>

<CommandPalette />
