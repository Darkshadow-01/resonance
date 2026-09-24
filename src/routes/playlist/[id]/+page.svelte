<script lang="ts">
  import { page } from '$app/stores';
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { getPlaylists, getPlaylistTracks } from '$lib/services/queries';
  import { renamePlaylist, deletePlaylist, removeTrackFromPlaylist } from '$lib/services/playlists';
  import type { PlaylistRow, TrackRow } from '$lib/services/types';
  import { formatDuration } from '$lib/utils/format';
  import { player } from '$lib/stores/player.svelte';
  import { downloads } from '$lib/stores/downloads.svelte';
  import { toast } from '$lib/stores/toast.svelte';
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
    if (!playlistId || !renameValue.trim() || !playlist) return;
    try {
      await renamePlaylist(playlistId, renameValue.trim());
      playlist = { ...playlist, name: renameValue.trim() };
      isRenaming = false;
      toast.showToast({ type: 'success', title: 'Playlist renamed', message: '' });
    } catch (e: unknown) {
      toast.showToast({
        type: 'error',
        title: 'Rename failed',
        message: e instanceof Error ? e.message : 'Could not rename playlist',
      });
    }
  }

  async function confirmDelete() {
    if (!playlistId) return;
    try {
      await deletePlaylist(playlistId);
      toast.showToast({ type: 'success', title: 'Playlist deleted', message: '' });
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
    if (!playlistId) return;
    try {
      await removeTrackFromPlaylist(playlistId, index);
      tracks = tracks.filter((_, i) => i !== index);
      if (playlist) {
        playlist = {
          ...playlist,
          song_count: Math.max(0, (playlist.song_count ?? tracks.length + 1) - 1),
        };
      }
      toast.showToast({ type: 'success', title: 'Removed from playlist', message: '' });
    } catch (e: unknown) {
      toast.showToast({
        type: 'error',
        title: 'Remove failed',
        message: e instanceof Error ? e.message : 'Could not remove track',
      });
    }
  }
</script>

<div class="p-6 max-w-5xl mx-auto">
  <header class="flex items-center gap-4 mb-6">
    <a
      href="/playlists"
      class="transition-colors"
      style="color: var(--text-secondary);"
      aria-label="Go back to playlists"
    >
      <ArrowLeft size={20} />
    </a>
    <h1 class="text-lg font-bold tracking-tight truncate" style="color: var(--text-primary);">
      {playlist ? playlist.name : 'Loading...'}
    </h1>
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
        className="w-40 h-40 rounded-xl shrink-0 shadow-xl"
      />
      <div>
        <p
          class="text-xs font-semibold uppercase tracking-wider mb-2"
          style="color: var(--text-secondary);"
        >
          Playlist
        </p>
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
              class="rounded-lg px-3 py-2 text-sm"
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
          <h2
            class="text-4xl font-bold tracking-tight mb-2"
            style="color: var(--text-primary); font-family: var(--font-heading);"
          >
            {playlist.name}
          </h2>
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
            class="rounded-full p-3 transition-transform hover:scale-105 shadow-lg flex items-center justify-center"
            style="background: var(--color-white); color: var(--color-zinc-950);"
            aria-label="Play playlist"
          >
            <Play size={20} fill="currentColor" />
          </button>
          <button
            onclick={downloadPlaylist}
            disabled={isDownloading}
            class="rounded-full p-3 transition-colors shadow-lg flex items-center justify-center disabled:opacity-50"
            style="background: var(--bg-elevated); color: var(--text-secondary);"
            aria-label="Download playlist"
          >
            {#if isDownloading}
              <Check size={18} style="color: var(--success-light);" />
            {:else}
              <CloudDownload size={18} />
            {/if}
          </button>
          <button
            onclick={() => {
              renameValue = playlist?.name ?? '';
              isRenaming = true;
            }}
            class="rounded-full p-3 transition-colors shadow-lg flex items-center justify-center"
            style="background: var(--bg-elevated); color: var(--text-secondary);"
            aria-label="Rename playlist"
          >
            <Pencil size={18} />
          </button>
          <button
            onclick={() => (showDelete = true)}
            class="rounded-full p-3 transition-colors shadow-lg flex items-center justify-center"
            style="background: var(--bg-elevated); color: var(--error-light, #f87171);"
            aria-label="Delete playlist"
          >
            <Trash2 size={18} />
          </button>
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
                style="background: #dc2626;"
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
            <button
              onclick={() => removeAt(i)}
              class="self-center p-2 rounded-lg transition-colors hover:bg-white/10 shrink-0"
              style="color: var(--text-tertiary);"
              aria-label="Remove {track.title} from playlist"
            >
              <X size={16} />
            </button>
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
