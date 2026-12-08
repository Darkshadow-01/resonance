<script lang="ts">
  import { page } from '$app/stores';
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { getPlaylists, getPlaylistTracks } from '$lib/services/queries';
  import { registerPlaylistSnapshot } from '$lib/services/offline-outbox';
  import {
    renamePlaylist,
    deletePlaylist,
    removeTrackFromPlaylist,
    reorderPlaylist,
  } from '$lib/services/playlists';
  import type { PlaylistRow, TrackRow } from '$lib/services/types';
  import { formatDuration } from '$lib/utils/format';
  import { player } from '$lib/stores/player.svelte';
  import { downloads } from '$lib/stores/downloads.svelte';
  import { toast } from '$lib/stores/toast.svelte';
  import { auth } from '$lib/stores/auth.svelte';
  import TrackRowComponent from '$lib/components/Library/TrackRow.svelte';
  import CollectionTransport from '$lib/components/Library/CollectionTransport.svelte';
  import VirtualList from '$lib/components/Library/VirtualList.svelte';
  import {
    ArrowLeft,
    ListMusic,
    CloudDownload,
    Check,
    Pencil,
    Trash2,
    X,
    ChevronUp,
    ChevronDown,
    Pin,
    PinOff,
  } from '@lucide/svelte';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';
  import SmartBadge from '$lib/components/Common/SmartBadge.svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import { shuffle } from '$lib/utils/shuffle';
  import { pinned } from '$lib/stores/pinned.svelte';

  let playlistId = $page.params.id;
  let playlist: PlaylistRow | null = $state(null);
  let tracks: TrackRow[] = $state([]);
  let isLoading = $state(true);
  let isDownloading = $state(false);
  let isRenaming = $state(false);
  let renameValue = $state('');
  let showDelete = $state(false);
  let isReordering = $state(false);

  /** Owner-only mutations; unknown owner (None) treated as editable until server rejects. */
  const canEdit = $derived.by(() => {
    if (!playlist) return false;
    // Ticket 36: a smart playlist is derived by the server. The backend does
    // not guard these writes and the server dead-letters them, so the whole
    // edit surface (rename / delete / remove / reorder) is absent rather than
    // present-and-failing. Play and queue are untouched.
    if (playlist.smart) return false;
    if (!playlist.owner || !auth.username) return true;
    return playlist.owner === auth.username;
  });

  /** Start the playlist from the top, in order. */
  function playPlaylist() {
    const first = tracks[0];
    if (first) player.playTrack(first, tracks);
  }

  /** Start the playlist on a shuffled copy (Fisher–Yates helper); `tracks` itself
      — and therefore the visible order — is left untouched. */
  function shufflePlay() {
    const shuffled = shuffle(tracks);
    const first = shuffled[0];
    if (first) player.playTrack(first, shuffled);
  }

  async function reload() {
    if (!playlistId) return;
    try {
      const allPlaylists = await getPlaylists();
      playlist = allPlaylists.find((p) => p.id === playlistId) || null;
      tracks = await getPlaylistTracks(playlistId);
      registerPlaylistSnapshot(
        playlistId,
        tracks.map((t) => t.id),
      );
    } catch (e: unknown) {
      console.error('Failed to load playlist:', sanitizeErrorMessage(e));
    } finally {
      isLoading = false;
    }
  }

  onMount(reload);

  async function downloadPlaylist() {
    if (!tracks.length || isDownloading) return;
    isDownloading = true;
    try {
      for (const track of tracks) {
        await downloads.downloadTrack(track.id, {
          title: track.title ?? undefined,
          artist: track.artist ?? undefined,
          coverArt: track.cover_art,
        });
      }
    } catch (e) {
      console.error('Download failed:', sanitizeErrorMessage(e));
    } finally {
      isDownloading = false;
    }
  }

  async function submitRename() {
    if (!playlistId || !renameValue.trim() || !playlist || !canEdit) return;
    try {
      const applied = await renamePlaylist(playlistId, renameValue.trim());
      playlist = { ...playlist, name: renameValue.trim() };
      isRenaming = false;
      if (applied) {
        toast.showToast({ type: 'success', title: 'Playlist renamed', message: '' });
      }
    } catch (e: unknown) {
      toast.showToast({
        type: 'error',
        title: 'Rename failed',
        message: sanitizeErrorMessage(e, 'Could not rename playlist'),
      });
    }
  }

  async function confirmDelete() {
    if (!playlistId || !canEdit) return;
    try {
      const applied = await deletePlaylist(playlistId);
      if (applied) {
        toast.showToast({ type: 'success', title: 'Playlist deleted', message: '' });
      }
      // Queued delete: leave anyway — the queue removes it on reconnect.
      await goto('/playlists');
    } catch (e: unknown) {
      toast.showToast({
        type: 'error',
        title: 'Delete failed',
        message: sanitizeErrorMessage(e, 'Could not delete playlist'),
      });
      showDelete = false;
    }
  }

  async function removeAt(index: number) {
    if (!playlistId || !canEdit) return;
    try {
      const applied = await removeTrackFromPlaylist(playlistId, index);
      tracks = tracks.filter((_, i) => i !== index);
      if (playlist) {
        playlist = {
          ...playlist,
          song_count: Math.max(0, (playlist.song_count ?? tracks.length + 1) - 1),
        };
      }
      if (applied) {
        toast.showToast({ type: 'success', title: 'Removed from playlist', message: '' });
      }
    } catch (e: unknown) {
      toast.showToast({
        type: 'error',
        title: 'Remove failed',
        message: sanitizeErrorMessage(e, 'Could not remove track'),
      });
    }
  }

  async function moveTrack(from: number, to: number) {
    if (!playlistId || !canEdit || isReordering) return;
    if (to < 0 || to >= tracks.length || from === to) return;
    const next = [...tracks];
    const [item] = next.splice(from, 1);
    if (!item) return;
    next.splice(to, 0, item);
    isReordering = true;
    try {
      const applied = await reorderPlaylist(
        playlistId,
        next.map((t) => t.id),
      );
      tracks = next;
      if (applied) {
        toast.showToast({ type: 'success', title: 'Playlist reordered', message: '' });
      }
    } catch (e: unknown) {
      toast.showToast({
        type: 'error',
        title: 'Reorder failed',
        message: sanitizeErrorMessage(e, 'Could not reorder playlist'),
      });
    } finally {
      isReordering = false;
    }
  }
</script>

{#snippet playlistRow(track: TrackRow, i: number)}
  <!-- Below `md` the side cluster is hidden and the row's own ⋯ overflow
       menu owns Move up / Move down / Remove (the P0-7 fix, second pass):
       a 120px side cluster at 390px squeezed the title column to ~34px of
       text — three truncated characters next to empty space. Folded into
       the menu, the row takes the full content width and titles render in
       full (app.css documents the column math). The `close` callback runs
       before the action so the menu dismisses on the async paths too. -->
  {#snippet rowMenu(close: () => void)}
    <button
      type="button"
      role="menuitem"
      class="track-row-menu-item"
      disabled={i === 0 || isReordering}
      onclick={() => {
        close();
        void moveTrack(i, i - 1);
      }}
    >
      Move up
    </button>
    <button
      type="button"
      role="menuitem"
      class="track-row-menu-item"
      disabled={i === tracks.length - 1 || isReordering}
      onclick={() => {
        close();
        void moveTrack(i, i + 1);
      }}
    >
      Move down
    </button>
    <button
      type="button"
      role="menuitem"
      class="track-row-menu-item"
      onclick={() => {
        close();
        void removeAt(i);
      }}
    >
      Remove from playlist
    </button>
  {/snippet}
  <div class="flex items-stretch gap-2">
    <!-- Grid/column behavior is app.css's mobile row grid note; the side
         cluster hides below md and the row menu above owns reorder there. -->
    <div class="flex-1 min-w-0">
      <TrackRowComponent
        {track}
        index={i}
        queue={tracks}
        menuActions={canEdit ? rowMenu : undefined}
      />
    </div>
    {#if canEdit}
      <!-- Own cluster with gap-3: each 32px button carries a 44px touch
           halo reaching 6px past its box, so two halos need 12px between
           boxes to meet at equality instead of stealing taps (DESIGN.md §5
           "sum the reaches"). The row↔cluster gap stays gap-2 (8px ≥ 1+6):
           the star's halo reaches ~1px past the row's padding edge.
           Hidden below md (768px — the shared mobile-row breakpoint): the
           row menu above owns reorder/remove at phone widths. -->
      <div class="hidden md:flex items-center gap-3 self-center shrink-0">
        <button
          onclick={() => moveTrack(i, i - 1)}
          disabled={i === 0 || isReordering}
          class="p-2 rounded-lg transition-colors hover:bg-white/10 shrink-0 disabled:opacity-30 touch-44"
          style="color: var(--text-tertiary);"
          aria-label="Move {track.title} up"
        >
          <ChevronUp size={16} />
        </button>
        <button
          onclick={() => moveTrack(i, i + 1)}
          disabled={i === tracks.length - 1 || isReordering}
          class="p-2 rounded-lg transition-colors hover:bg-white/10 shrink-0 disabled:opacity-30 touch-44"
          style="color: var(--text-tertiary);"
          aria-label="Move {track.title} down"
        >
          <ChevronDown size={16} />
        </button>
        <button
          onclick={() => removeAt(i)}
          class="p-2 rounded-lg transition-colors hover:bg-white/10 shrink-0 touch-44"
          style="color: var(--text-tertiary);"
          aria-label="Remove {track.title} from playlist"
        >
          <X size={16} />
        </button>
      </div>
    {/if}
  </div>
{/snippet}

<div class="p-4 md:p-6 max-w-5xl mx-auto">
  <header class="flex items-center gap-4 mb-6">
    <a
      href="/playlists"
      class="transition-colors touch-44"
      style="color: var(--text-secondary);"
      aria-label="Go back to playlists"
    >
      <ArrowLeft size={20} />
    </a>
  </header>

  {#if isLoading}
    <div class="flex justify-center py-24">
      <div class="spinner w-8 h-8" aria-hidden="true"></div>
    </div>
  {:else if playlist}
    <!-- Stack below 640px (390px targets): the 160px artwork + gap + heading
         row overflowed narrow viewports; artwork shrinks to 128px on mobile. -->
    <div class="flex flex-col sm:flex-row sm:items-center gap-4 sm:gap-6 mb-8">
      <Artwork
        fallbackIcon={ListMusic}
        fadeIn={false}
        className="w-32 h-32 sm:w-40 sm:h-40 rounded-[var(--artwork-radius-hero)] shrink-0 shadow-2xl"
      />
      <div class="min-w-0">
        <p class="eyebrow mb-2 flex items-center gap-2" style="color: var(--text-secondary);">
          Playlist
          {#if playlist.smart}
            <SmartBadge />
          {/if}
        </p>
        <!-- Single title for the page (mirrors album/artist: hero is the h1) —
             the header back-bar used to repeat the same name at h1 AND h2,
             with the h2 (36px, synthetic bold) outranking it.
             It stays mounted while the rename form is open (sr-only rather
             than removed): dropping it left the page with no h1 at all, which
             is the heading outline a screen reader navigates by. -->
        <h1 class="heading heading-1 heading-serif mb-2 break-words{isRenaming ? ' sr-only' : ''}">
          {playlist.name}
        </h1>
        {#if isRenaming}
          <form
            class="flex flex-wrap gap-2 mb-2"
            onsubmit={(e) => {
              e.preventDefault();
              void submitRename();
            }}
          >
            <input
              type="text"
              bind:value={renameValue}
              class="min-w-0 flex-1 rounded-lg px-3 py-3 text-sm"
              style="background: var(--color-surface-2); border: var(--border-w) solid var(--border); color: var(--input-text);"
              aria-label="Playlist name"
            />
            <button type="submit" class="btn btn-primary btn-sm" disabled={!renameValue.trim()}>
              Save
            </button>
            <button
              type="button"
              class="btn btn-secondary btn-sm"
              onclick={() => (isRenaming = false)}
            >
              Cancel
            </button>
          </form>
        {/if}
        <p class="text-sm" style="color: var(--text-tertiary);">
          {playlist.song_count || tracks.length} tracks{playlist.duration
            ? ` · ${formatDuration(playlist.duration, 'long')}`
            : ''}
        </p>
        {#if playlist.comment}
          <p class="text-sm mt-1" style="color: var(--text-secondary);">{playlist.comment}</p>
        {/if}
        <div class="mt-6 flex flex-wrap items-center gap-4">
          <CollectionTransport
            playLabel="Play playlist"
            shuffleLabel="Shuffle play playlist"
            onPlay={playPlaylist}
            onShuffle={shufflePlay}
          />
          <button
            onclick={downloadPlaylist}
            disabled={isDownloading}
            class="btn btn-secondary rounded-full p-3 transition-colors flex items-center justify-center disabled:opacity-50 touch-44"
            aria-label="Download playlist"
          >
            {#if isDownloading}
              <Check size={18} style="color: var(--success-light);" />
            {:else}
              <CloudDownload size={18} />
            {/if}
          </button>
          <button
            type="button"
            onclick={() => {
              if (!playlist) return;
              void pinned.toggle({
                kind: 'playlist',
                entityId: playlist.id,
                title: playlist.name,
                subtitle: 'Playlist',
                coverArt: playlist.cover_art,
              });
            }}
            disabled={pinned.isSaving}
            class="btn btn-secondary rounded-full p-3 transition-colors flex items-center justify-center disabled:opacity-50 touch-44"
            style="color: {pinned.isPinned('playlist', playlist.id)
              ? 'var(--accent)'
              : 'var(--text-secondary)'};"
            aria-label={pinned.isPinned('playlist', playlist.id)
              ? `Unpin ${playlist.name}`
              : `Pin ${playlist.name} to comforts`}
            aria-pressed={pinned.isPinned('playlist', playlist.id)}
          >
            {#if pinned.isPinned('playlist', playlist.id)}
              <PinOff size={18} />
            {:else}
              <Pin size={18} />
            {/if}
          </button>
          {#if canEdit}
            <button
              onclick={() => {
                renameValue = playlist?.name ?? '';
                isRenaming = true;
              }}
              class="rounded-full p-3 transition-colors shadow-lg flex items-center justify-center touch-44"
              style="background: var(--bg-elevated); color: var(--text-secondary);"
              aria-label="Rename playlist"
            >
              <Pencil size={18} />
            </button>
            <button
              onclick={() => (showDelete = true)}
              class="rounded-full p-3 transition-colors shadow-lg flex items-center justify-center touch-44"
              style="background: var(--bg-elevated); color: var(--error-light);"
              aria-label="Delete playlist"
            >
              <Trash2 size={18} />
            </button>
          {/if}
        </div>
        {#if showDelete}
          <div
            class="mt-4 p-4 rounded-xl text-sm"
            style="background: var(--error-muted); border: var(--border-w) solid rgba(239, 68, 68, 0.25);"
            role="alertdialog"
            aria-label="Confirm delete playlist"
          >
            <p class="mb-3" style="color: var(--error-light);">
              Delete “{playlist.name}”? This removes it from the server.
            </p>
            <div class="flex gap-2">
              <button class="btn btn-secondary btn-sm" onclick={() => (showDelete = false)}>
                Cancel
              </button>
              <button class="btn btn-danger btn-sm" onclick={confirmDelete}> Delete </button>
            </div>
          </div>
        {/if}
      </div>
    </div>

    {#if tracks.length > 0}
      <VirtualList items={tracks} ariaLabel="Playlist tracks" row={playlistRow} />
    {:else}
      <EmptyState
        icon={ListMusic}
        title="This playlist is empty"
        description="Search for tracks and add them to this playlist."
        action={{ label: 'Search for tracks', href: '/search' }}
      />
    {/if}
  {:else}
    <EmptyState
      icon={ListMusic}
      title="Playlist not found"
      description="This playlist may have been removed."
      action={{ label: 'Back to playlists', href: '/playlists' }}
    />
  {/if}
</div>
