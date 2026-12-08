<script lang="ts">
  import { onMount } from 'svelte';
  import { runSync } from '$lib/services/sync';
  import { getPlaylists } from '$lib/services/queries';
  import { createPlaylist } from '$lib/services/playlists';
  import type { PlaylistRow } from '$lib/services/types';
  import { formatDuration } from '$lib/utils/format';
  import { ListMusic, RefreshCw, Plus } from '@lucide/svelte';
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
  <div class="flex items-start justify-between mb-8">
    <div>
      <!-- Doc library header: mono eyebrow over the serif heading, with a
           real count line beneath -->
      <p class="eyebrow mb-2" style="color: var(--text-muted);">Playlists</p>
      <Heading level={1}>Playlists</Heading>
      {#if !isLoading}
        <p class="meta mt-2" style="color: var(--text-tertiary);">
          {playlists.length}
          {playlists.length === 1 ? 'playlist' : 'playlists'}
        </p>
      {/if}
    </div>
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
    <!-- Doc playlist cards (Library frame, "Playlists" section): the sleeve is
         the card — serif title over the top-left, mono meta over the
         bottom-left, caption repeated below. -->
    <div class="grid grid-cols-2 md:grid-cols-3 desktop:grid-cols-5 gap-6">
      {#each playlists as playlist (playlist.id)}
        {@const accents = ['var(--color-teal-400)', 'var(--accent)', 'var(--color-coral-400)']}
        {@const accent =
          accents[[...playlist.id].reduce((h, c) => h + c.charCodeAt(0), 0) % accents.length]}
        <a
          href="/playlist/{playlist.id}"
          class="group relative flex flex-col min-w-0 rounded-xl border border-[var(--album-card-border)] hover:border-[var(--album-card-border-hover)] transition-colors duration-base no-underline"
        >
          <div class="relative mb-2.5 overflow-hidden rounded-t-xl aspect-square">
            <div aria-hidden="true" class="w-full h-full">
              {#if playlist.cover_art}
                {@const coverUrl = getCoverArtUrl(auth, playlist.cover_art, '300')}
                <Artwork
                  src={coverUrl}
                  alt=""
                  fallbackIcon={ListMusic}
                  className="w-full h-full aspect-square"
                  showGradient
                />
              {:else}
                <div class="w-full h-full flex items-center justify-center bg-[var(--bg-elevated)]">
                  <ListMusic size={28} class="text-[var(--text-tertiary)]" />
                </div>
              {/if}
            </div>
            <!-- Legibility scrims for the overlaid title / meta -->
            <div
              aria-hidden="true"
              class="absolute inset-x-0 top-0 h-16 pointer-events-none bg-gradient-to-b from-[rgba(13,11,9,0.55)] to-transparent"
            ></div>
            <div
              aria-hidden="true"
              class="absolute inset-x-0 bottom-0 h-14 pointer-events-none bg-gradient-to-t from-[rgba(13,11,9,0.65)] to-transparent"
            ></div>
            <div
              aria-hidden="true"
              class="absolute inset-x-0 top-0 h-0.5 pointer-events-none"
              style:background={accent}
            ></div>
            <p
              class="absolute top-2.5 left-3 right-3 truncate text-lg leading-tight text-[var(--text-primary)]"
              title={playlist.name}
              style:font-family="var(--font-display)"
            >
              {playlist.name}
            </p>
            <p
              class="absolute bottom-2.5 left-3 right-3 truncate text-xs font-mono tracking-wider uppercase text-[var(--text-secondary)]"
            >
              {#if playlist.song_count}{`${playlist.song_count} ${playlist.song_count === 1 ? 'track' : 'tracks'}`}{/if}{#if playlist.duration}
                · {formatDuration(playlist.duration, 'long')}{/if}
            </p>
          </div>
          <div class="min-w-0 px-0.5 pb-1">
            <div class="flex items-center gap-2 min-w-0">
              <p
                class="text-sm font-medium truncate leading-snug text-[var(--album-card-text)]"
                title={playlist.name}
              >
                {playlist.name}
              </p>
              {#if playlist.smart}
                <SmartBadge />
              {/if}
            </div>
            <div class="meta flex items-center gap-1.5 min-w-0 mt-0.5 text-[var(--text-tertiary)]">
              {#if playlist.song_count}
                <span class="shrink-0 whitespace-nowrap">
                  {`${playlist.song_count} ${playlist.song_count === 1 ? 'track' : 'tracks'}`}
                </span>
              {/if}
              {#if playlist.comment}
                {#if playlist.song_count}
                  <span class="shrink-0" aria-hidden="true">·</span>
                {/if}
                <span class="min-w-0 truncate">{playlist.comment}</span>
              {/if}
              {#if playlist.duration}
                {#if playlist.song_count || playlist.comment}
                  <span class="shrink-0" aria-hidden="true">·</span>
                {/if}
                <span class="shrink-0 whitespace-nowrap">
                  {formatDuration(playlist.duration, 'long')}
                </span>
              {/if}
            </div>
          </div>
        </a>
      {/each}
    </div>
  {/if}
</div>

<CommandPalette />
