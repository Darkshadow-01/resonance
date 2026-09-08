<script lang="ts">
  import type { AlbumRow } from '$lib/services/types';
  import { getCoverArtUrl, handleImageError } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import { downloads } from '$lib/stores/downloads.svelte';
  import { getTracksByAlbum } from '$lib/services/queries';
  import { Disc3, CloudDownload, Check } from '@lucide/svelte';

  let { album }: { album: AlbumRow } = $props();
  let isDownloading = $state(false);

  const coverUrl = $derived(getCoverArtUrl(auth, album.cover_art, '300'));

  async function downloadAlbum(e: Event) {
    e.preventDefault();
    e.stopPropagation();
    if (isDownloading) return;
    isDownloading = true;
    try {
      const tracks = await getTracksByAlbum(album.id);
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

<a href="/album/{album.id}" class="group flex flex-col gap-2">
  <div class="relative aspect-square rounded-lg overflow-hidden bg-zinc-800">
    {#if coverUrl}
      <img
        src={coverUrl}
        alt={album.name}
        class="w-full h-full object-cover group-hover:scale-105 transition-transform duration-300"
        loading="lazy"
        onerror={handleImageError}
      />
    {:else}
      <div class="w-full h-full flex items-center justify-center text-zinc-600">
        <Disc3 size={48} />
      </div>
    {/if}
    <button
      onclick={downloadAlbum}
      disabled={isDownloading}
      class="absolute top-2 right-2 p-2 rounded-full bg-black/70 backdrop-blur-sm text-white opacity-0 group-hover:opacity-100 transition-all hover:bg-black/90 disabled:opacity-50 border border-white/10"
      aria-label="Download album"
    >
      {#if isDownloading}
        <Check size={14} class="text-emerald-400" />
      {:else}
        <CloudDownload size={14} />
      {/if}
    </button>
  </div>
  <div class="min-w-0">
    <p class="text-sm font-medium text-white truncate">{album.name}</p>
    <p class="text-xs text-zinc-400 truncate">
      {album.artist}{album.year ? ` · ${album.year}` : ''}
    </p>
  </div>
</a>
