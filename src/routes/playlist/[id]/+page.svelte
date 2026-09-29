<script lang="ts">
  import { page } from '$app/stores';
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { getPlaylists, getPlaylistTracks } from '$lib/services/queries';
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
  import {
    ArrowLeft,
    Play,
    ListMusic,
    CloudDownload,
    Check,
    Pencil,
    Trash2,
    X,
    ChevronUp,
    ChevronDown,
  } from '@lucide/svelte';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';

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
    if (!playlist.owner || !auth.username) return true;
    return playlist.owner === auth.username;
  });

  async function reload() {
    if (!playlistId) return;
    try {
      const allPlaylists = await getPlaylists();
      playlist = allPlaylists.find((p) => p.id === playlistId) || null;
      tracks = await getPlaylistTracks(playlistId);
    } catch (e: unknown) {
      console.error(e instanceof Error ? e.message : String(e));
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
        await downloads.downloadTrack(track.id);
      }
    } catch (e) {
      console.error('Download failed:', e);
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
        message: e instanceof Error ? e.message : 'Could not rename playlist',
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
        message: e instanceof Error ? e.message : 'Could not delete playlist',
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
        message: e instanceof Error ? e.message : 'Could not remove track',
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
        message: e instanceof Error ? e.message : 'Could not reorder playlist',
      });
    } finally {
      isReordering = false;
    }
  }
</script>

<div class="p-6 max-w-5xl mx-auto">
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
      <div
        class="w-8 h-8 border-2 rounded-full animate-spin"
        style="border-color: rgba(255,255,255,0.3); border-top-color: var(--color-white);"
      ></div>
    </div>
  {:else if playlist}
    <div class="flex items-center gap-6 mb-8">
      <Artwork
        fallbackIcon={ListMusic}
        fadeIn={false}
        className="w-40 h-40 rounded-[var(--artwork-radius-hero)] shrink-0 shadow-2xl"
      />
      <div>
        <p class="eyebrow mb-2" style="color: var(--text-secondary);">Playlist</p>
        {#if isRenaming}
          <form
            class="flex gap-2 mb-2"
            onsubmit={(e) => {
              e.preventDefault();
              void submitRename();
            }}
          >
            <input
              type="text"
              bind:value={renameValue}
              class="rounded-lg px-3 py-3 text-sm"
              style="background: var(--color-surface-2); border: 1px solid var(--border); color: var(--input-text);"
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
        {:else}
          <!-- Single title for the page (mirrors album/artist: hero is the h1) —
               the header back-bar used to repeat the same name at h1 AND h2,
               with the h2 (36px, synthetic bold) outranking it. -->
          <h1 class="heading heading-1 heading-serif mb-2 break-words">
            {playlist.name}
          </h1>
        {/if}
        <p class="text-sm" style="color: var(--text-tertiary);">
          {playlist.song_count || tracks.length} tracks{playlist.duration
            ? ` · ${formatDuration(playlist.duration, 'long')}`
            : ''}
        </p>
        {#if playlist.comment}
          <p class="text-sm mt-1" style="color: var(--text-secondary);">{playlist.comment}</p>
        {/if}
        <div class="mt-4 flex items-center gap-3 flex-wrap">
          <button
            onclick={() => {
              const first = tracks[0];
              if (first) player.playTrack(first, tracks);
            }}
            class="rounded-full p-3 transition-transform duration-150 hover:scale-[1.02] active:scale-[0.98] flex items-center justify-center btn-primary"
            aria-label="Play playlist"
          >
            <Play size={20} fill="currentColor" />
          </button>
          <button
            onclick={downloadPlaylist}
            disabled={isDownloading}
            class="rounded-full p-3 transition-colors flex items-center justify-center disabled:opacity-50 touch-44"
            style="background: rgba(255,255,255,0.08); color: var(--text-primary);"
            aria-label="Download playlist"
          >
            {#if isDownloading}
              <Check size={18} style="color: var(--success-light);" />
            {:else}
              <CloudDownload size={18} />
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
              style="background: var(--bg-elevated); color: var(--error-light, #f87171);"
              aria-label="Delete playlist"
            >
              <Trash2 size={18} />
            </button>
          {/if}
        </div>
        {#if showDelete}
          <div
            class="mt-4 p-4 rounded-xl text-sm"
            style="background: var(--error-muted); border: 1px solid rgba(239, 68, 68, 0.25);"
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
              <button
                class="btn btn-primary btn-sm"
                style="background: var(--error-hover);"
                onclick={confirmDelete}
              >
                Delete
              </button>
            </div>
          </div>
        {/if}
      </div>
    </div>

    {#if tracks.length > 0}
      <div class="flex flex-col gap-0.5">
        {#each tracks as track, i (track.id + ':' + i)}
          <div class="flex items-stretch gap-2">
            <div class="flex-1 min-w-0">
              <TrackRowComponent {track} index={i} queue={tracks} />
            </div>
            {#if canEdit}
              <button
                onclick={() => moveTrack(i, i - 1)}
                disabled={i === 0 || isReordering}
                class="self-center p-2 rounded-lg transition-colors hover:bg-white/10 shrink-0 disabled:opacity-30 touch-44"
                style="color: var(--text-tertiary);"
                aria-label="Move {track.title} up"
              >
                <ChevronUp size={16} />
              </button>
              <button
                onclick={() => moveTrack(i, i + 1)}
                disabled={i === tracks.length - 1 || isReordering}
                class="self-center p-2 rounded-lg transition-colors hover:bg-white/10 shrink-0 disabled:opacity-30 touch-44"
                style="color: var(--text-tertiary);"
                aria-label="Move {track.title} down"
              >
                <ChevronDown size={16} />
              </button>
              <button
                onclick={() => removeAt(i)}
                class="self-center p-2 rounded-lg transition-colors hover:bg-white/10 shrink-0 touch-44"
                style="color: var(--text-tertiary);"
                aria-label="Remove {track.title} from playlist"
              >
                <X size={16} />
              </button>
            {/if}
          </div>
        {/each}
      </div>
    {:else}
      <EmptyState
        icon={ListMusic}
        title="This playlist is empty"
        description="Search for tracks and add them to this playlist."
      />
    {/if}
  {:else}
    <EmptyState
      icon={ListMusic}
      title="Playlist not found"
      description="This playlist may have been removed."
    />
  {/if}
</div>
