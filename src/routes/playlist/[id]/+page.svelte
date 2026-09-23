<script lang="ts">
  import { page } from '$app/stores';
  import { onMount } from 'svelte';
  import { getPlaylists, getPlaylistTracks } from '$lib/services/queries';
  import type { PlaylistRow, TrackRow } from '$lib/services/types';
  import { formatDuration } from '$lib/utils/format';
  import { player } from '$lib/stores/player.svelte';
  import { downloads } from '$lib/stores/downloads.svelte';
  import TrackRowComponent from '$lib/components/Library/TrackRow.svelte';
  import { ArrowLeft, Play, ListMusic, CloudDownload, Check } from '@lucide/svelte';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';

  let playlistId = $page.params.id;
  let playlist: PlaylistRow | null = $state(null);
  let tracks: TrackRow[] = $state([]);
  let isLoading = $state(true);
  let isDownloading = $state(false);

  onMount(async () => {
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
  });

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
</script>

<div class="p-6 max-w-5xl mx-auto">
  <header class="flex items-center gap-4 mb-6">
    <a href="/playlists" class="transition-colors" style="color: var(--text-secondary);" aria-label="Go back to playlists">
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
        <h2
          class="text-4xl font-bold tracking-tight mb-2"
          style="color: var(--text-primary); font-family: var(--font-heading);"
        >
          {playlist.name}
        </h2>
        <p class="text-sm" style="color: var(--text-tertiary);">
          {playlist.song_count || tracks.length} tracks{playlist.duration
            ? ` · ${formatDuration(playlist.duration, 'long')}`
            : ''}
        </p>
        {#if playlist.comment}
          <p class="text-sm mt-1" style="color: var(--text-secondary);">{playlist.comment}</p>
        {/if}
        <div class="mt-4 flex items-center gap-3">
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
        </div>
      </div>
    </div>

    {#if tracks.length > 0}
      <div class="flex flex-col gap-0.5">
        {#each tracks as track, i (track.id)}
          <TrackRowComponent {track} index={i} queue={tracks} />
        {/each}
      </div>
    {:else}
      <EmptyState
        icon={ListMusic}
        title="This playlist is empty"
        description="Add tracks to this playlist in Navidrome."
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
