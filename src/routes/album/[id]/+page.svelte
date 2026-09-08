<script lang="ts">
  import { page } from '$app/stores';
  import { onMount } from 'svelte';
  import { getTracksByAlbum, getAllAlbums } from '$lib/services/queries';
  import type { TrackRow, AlbumRow } from '$lib/services/types';
  import { handleError } from '$lib/services/error';
  import { player } from '$lib/stores/player.svelte';
  import { getCoverArtUrl, handleImageError } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import TrackRowComponent from '$lib/components/Library/TrackRow.svelte';
  import StarButton from '$lib/components/Common/StarButton.svelte';
  import { ArrowLeft, Play, Music, CloudDownload, Check } from '@lucide/svelte';
  import { toast } from '$lib/stores/toast.svelte';
  import { downloadAlbumTracks } from '$lib/services/download';

  let albumId = $page.params.id;
  let album: AlbumRow | null = $state(null);
  let tracks: TrackRow[] = $state([]);
  let isLoading = $state(true);
  let isDownloading = $state(false);

  onMount(async () => {
    if (!albumId) return;
    try {
      const allAlbums = await getAllAlbums();
      album = allAlbums.find((a) => a.id === albumId) || null;
      tracks = await getTracksByAlbum(albumId);
    } catch (e: unknown) {
      console.error(handleError(e));
    } finally {
      isLoading = false;
    }
  });

  const coverUrl = $derived.by(() => {
    const a = album;
    return a ? getCoverArtUrl(auth, a.cover_art, '500') : null;
  });

  async function downloadAlbum() {
    if (!albumId || isDownloading) return;
    isDownloading = true;
    try {
      const enqueued = await downloadAlbumTracks(albumId);
      if (enqueued.length === 0) {
        toast.info('Album downloaded', 'All tracks are already downloaded');
      } else {
        toast.success('Download started', `Downloading ${enqueued.length} tracks`);
      }
    } catch (e) {
      toast.error('Download failed', 'Unable to start album download');
      console.error('Download failed:', e);
    } finally {
      isDownloading = false;
    }
  }
</script>

<div class="p-6 max-w-5xl mx-auto">
  <header class="flex items-center gap-4 mb-6">
    <a href="/" class="text-zinc-400 hover:text-white transition-colors">
      <ArrowLeft size={20} />
    </a>
    <h1 class="text-lg font-bold tracking-tight truncate">
      {album ? album.name : 'Loading...'}
    </h1>
  </header>

  {#if isLoading}
    <div class="flex justify-center py-24">
      <div class="w-8 h-8 border-2 border-white/30 border-t-white rounded-full animate-spin"></div>
    </div>
  {:else if album}
    <div class="flex flex-col md:flex-row gap-8 mb-8">
      <div
        class="w-56 h-56 shrink-0 rounded-lg overflow-hidden bg-zinc-800 shadow-2xl flex items-center justify-center"
      >
        {#if coverUrl}
          <img
            src={coverUrl}
            alt={album.name}
            class="w-full h-full object-cover"
            onerror={handleImageError}
          />
        {:else}
          <Music size={48} class="text-zinc-600" />
        {/if}
      </div>
      <div class="flex flex-col justify-end">
        <p class="text-xs font-semibold text-zinc-400 uppercase tracking-wider mb-2">Album</p>
        <h2 class="text-4xl md:text-5xl font-bold tracking-tight mb-4">{album.name}</h2>
        <p class="text-xl text-zinc-300 mb-2">{album.artist}</p>
        <p class="text-sm text-zinc-500">
          {album.year ? `${album.year} · ` : ''}{tracks.length} songs
        </p>

        <div class="mt-6 flex items-center gap-3">
          <button
            onclick={() => {
              const first = tracks[0];
              if (first) player.playTrack(first, tracks);
            }}
            class="bg-white text-zinc-950 rounded-full p-4 transition-transform hover:scale-105 shadow-lg shadow-white/10 flex items-center justify-center"
            aria-label="Play album"
          >
            <Play size={24} fill="currentColor" />
          </button>
          <button
            onclick={downloadAlbum}
            disabled={isDownloading}
            class="bg-zinc-800/80 text-zinc-300 rounded-full p-4 transition-all hover:bg-zinc-700 hover:text-white shadow-lg flex items-center justify-center disabled:opacity-50 border border-zinc-700/50"
            aria-label="Download album"
          >
            {#if isDownloading}
              <Check size={20} class="text-green-400" />
            {:else}
              <CloudDownload size={20} />
            {/if}
          </button>
          {#if album}
            <StarButton id={album.id} type="album" starred={!!album.starred} />
          {/if}
        </div>
      </div>
    </div>

    <div class="mt-8">
      <div
        class="grid grid-cols-[auto_1fr_auto] gap-4 px-4 py-2 border-b border-zinc-800 text-xs font-medium text-zinc-400 uppercase tracking-wider"
      >
        <div class="w-8 text-center">#</div>
        <div>Title</div>
        <div class="w-16 text-right">Duration</div>
      </div>

      <div class="mt-2 flex flex-col gap-0.5">
        {#each tracks as track, i (track.id)}
          <TrackRowComponent {track} index={i} queue={tracks} />
        {/each}
      </div>
    </div>
  {:else}
    <p class="text-center text-zinc-500 py-24">Album not found</p>
  {/if}
</div>
