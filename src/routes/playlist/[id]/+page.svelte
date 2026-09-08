<script lang="ts">
  import { page } from '$app/stores';
  import { onMount } from 'svelte';
  import { getPlaylists, getPlaylistTracks } from '$lib/services/queries';
  import type { PlaylistRow, TrackRow } from '$lib/services/types';
  import { handleError } from '$lib/services/error';
  import { formatDuration } from '$lib/utils/format';
  import { player } from '$lib/stores/player.svelte';
  import { downloads } from '$lib/stores/downloads.svelte';
  import TrackRowComponent from '$lib/components/Library/TrackRow.svelte';
  import { ArrowLeft, Play, ListMusic, CloudDownload, Check } from '@lucide/svelte';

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
      console.error(handleError(e));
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
    <a href="/playlists" class="text-zinc-400 hover:text-white transition-colors">
      <ArrowLeft size={20} />
    </a>
    <h1 class="text-lg font-bold tracking-tight truncate">
      {playlist ? playlist.name : 'Loading...'}
    </h1>
  </header>

  {#if isLoading}
    <div class="flex justify-center py-24">
      <div class="w-8 h-8 border-2 border-white/30 border-t-white rounded-full animate-spin"></div>
    </div>
  {:else if playlist}
    <div class="flex items-center gap-6 mb-8">
      <div
        class="w-40 h-40 rounded-xl bg-zinc-800 flex items-center justify-center shrink-0 shadow-xl"
      >
        <ListMusic size={40} class="text-zinc-600" />
      </div>
      <div>
        <p class="text-xs font-semibold text-zinc-400 uppercase tracking-wider mb-2">Playlist</p>
        <h2 class="text-4xl font-bold tracking-tight mb-2">{playlist.name}</h2>
        <p class="text-sm text-zinc-500">
          {playlist.song_count || tracks.length} tracks{playlist.duration
            ? ` · ${formatDuration(playlist.duration, 'long')}`
            : ''}
        </p>
        {#if playlist.comment}
          <p class="text-sm text-zinc-400 mt-1">{playlist.comment}</p>
        {/if}
        <div class="mt-4 flex items-center gap-3">
          <button
            onclick={() => {
              const first = tracks[0];
              if (first) player.playTrack(first, tracks);
            }}
            class="bg-white text-zinc-950 rounded-full p-3 transition-transform hover:scale-105 shadow-lg flex items-center justify-center"
            aria-label="Play playlist"
          >
            <Play size={20} fill="currentColor" />
          </button>
          <button
            onclick={downloadPlaylist}
            disabled={isDownloading}
            class="bg-zinc-800 text-zinc-300 rounded-full p-3 transition-colors hover:bg-zinc-700 shadow-lg flex items-center justify-center disabled:opacity-50"
            aria-label="Download playlist"
          >
            {#if isDownloading}
              <Check size={18} />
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
      <p class="text-zinc-500 text-center py-12">This playlist is empty</p>
    {/if}
  {:else}
    <p class="text-center text-zinc-500 py-24">Playlist not found</p>
  {/if}
</div>
