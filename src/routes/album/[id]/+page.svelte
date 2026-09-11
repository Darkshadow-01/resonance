<script lang="ts">
  import { page } from '$app/stores';
  import { onMount } from 'svelte';
  import { getTracksByAlbum, getAllAlbums } from '$lib/services/queries';
  import type { TrackRow, AlbumRow } from '$lib/services/types';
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
      console.error(e instanceof Error ? e.message : String(e));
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
    <a href="/" class="transition-colors" style="color: var(--text-secondary);">
      <ArrowLeft size={20} />
    </a>
    <h1 class="text-lg font-bold tracking-tight truncate" style="color: var(--text-primary);">
      {album ? album.name : 'Loading...'}
    </h1>
  </header>

  {#if isLoading}
    <div class="flex justify-center py-24">
      <div
        class="w-8 h-8 border-2 rounded-full animate-spin"
        style="border-color: rgba(255,255,255,0.3); border-top-color: var(--color-white);"
      ></div>
    </div>
  {:else if album}
    <div class="flex flex-col md:flex-row gap-8 mb-8">
      <div
        class="w-56 h-56 shrink-0 rounded-lg overflow-hidden shadow-2xl flex items-center justify-center"
        style="background: var(--bg-elevated);"
      >
        {#if coverUrl}
          <img
            src={coverUrl}
            alt={album.name}
            class="w-full h-full object-cover"
            onerror={handleImageError}
          />
        {:else}
          <Music size={48} style="color: var(--text-muted);" />
        {/if}
      </div>
      <div class="flex flex-col justify-end">
        <p
          class="text-xs font-semibold uppercase tracking-wider mb-2"
          style="color: var(--text-secondary);"
        >
          Album
        </p>
        <h2
          class="text-4xl md:text-5xl font-bold tracking-tight mb-4"
          style="color: var(--text-primary); font-family: var(--font-heading);"
        >
          {album.name}
        </h2>
        <p class="text-xl mb-2" style="color: var(--text-secondary);">{album.artist}</p>
        <p class="text-sm" style="color: var(--text-tertiary);">
          {album.year ? `${album.year} · ` : ''}{tracks.length} songs
        </p>

        <div class="mt-6 flex items-center gap-3">
          <button
            onclick={() => {
              const first = tracks[0];
              if (first) player.playTrack(first, tracks);
            }}
            class="rounded-full p-4 transition-transform hover:scale-105 shadow-lg flex items-center justify-center"
            style="background: var(--color-white); color: var(--color-zinc-950); box-shadow: 0 4px 20px rgba(255,255,255,0.1);"
            aria-label="Play album"
          >
            <Play size={24} fill="currentColor" />
          </button>
          <button
            onclick={downloadAlbum}
            disabled={isDownloading}
            class="rounded-full p-4 transition-all shadow-lg flex items-center justify-center disabled:opacity-50"
            style="background: var(--bg-elevated); color: var(--text-secondary); border: 1px solid var(--border-strong);"
            aria-label="Download album"
          >
            {#if isDownloading}
              <Check size={20} style="color: var(--success-light);" />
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
        class="grid grid-cols-[auto_1fr_auto_auto] gap-4 px-4 py-2 text-xs font-medium uppercase tracking-wider"
        style="border-bottom: 1px solid var(--border); color: var(--text-secondary);"
      >
        <div class="w-8 text-center">#</div>
        <div>Title</div>
        <div class="w-16 text-right">Duration</div>
        <div class="w-8"></div>
      </div>

      <div class="mt-2 flex flex-col gap-0.5">
        {#each tracks as track, i (track.id)}
          <TrackRowComponent {track} index={i} queue={tracks} />
        {/each}
      </div>
    </div>
  {:else}
    <p class="text-center py-24" style="color: var(--text-tertiary);">Album not found</p>
  {/if}
</div>
