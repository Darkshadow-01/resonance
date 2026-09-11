<script lang="ts">
  import type { AlbumRow } from '$lib/services/types';
  import { getCoverArtUrl, handleImageError } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import { downloadAlbumTracks } from '$lib/services/download';
  import { Disc3, CloudDownload, Check } from '@lucide/svelte';
  import StarButton from '$lib/components/Common/StarButton.svelte';

  let { album }: { album: AlbumRow } = $props();
  let isDownloading = $state(false);

  const coverUrl = $derived(getCoverArtUrl(auth, album.cover_art, '300'));

  async function downloadAlbum(e: Event) {
    e.preventDefault();
    e.stopPropagation();
    if (isDownloading) return;
    isDownloading = true;
    try {
      await downloadAlbumTracks(album.id);
    } catch (e) {
      console.error('Download failed:', e);
    } finally {
      isDownloading = false;
    }
  }
</script>

<a href="/album/{album.id}" class="group block">
  <div
    class="relative aspect-square rounded-xl overflow-hidden mb-3"
    style="background: var(--bg-elevated);"
  >
    {#if coverUrl}
      <img
        src={coverUrl}
        alt={album.name}
        class="w-full h-full object-cover transition-transform duration-500 ease-out group-hover:scale-105"
        loading="lazy"
        onerror={handleImageError}
      />
    {:else}
      <div class="w-full h-full flex items-center justify-center" style="color: var(--text-muted);">
        <Disc3 size={40} strokeWidth={1.5} />
      </div>
    {/if}

    <!-- Action buttons -->
    <div
      class="absolute top-3 right-3 flex items-center gap-1 opacity-0 group-hover:opacity-100 transition-all duration-200"
    >
      <div
        role="none"
        onclick={(e) => {
          e.preventDefault();
          e.stopPropagation();
        }}
        onkeydown={(e) => e.stopPropagation()}
      >
        <StarButton id={album.id} type="album" starred={!!album.starred} />
      </div>
      <button
        onclick={downloadAlbum}
        disabled={isDownloading}
        class="p-2.5 rounded-full transition-all disabled:opacity-50"
        style="background: rgba(0, 0, 0, 0.7); backdrop-filter: blur(8px); border: 1px solid rgba(255, 255, 255, 0.08); color: var(--text-primary);"
        aria-label="Download album"
      >
        {#if isDownloading}
          <Check size={14} style="color: var(--success-light);" />
        {:else}
          <CloudDownload size={14} />
        {/if}
      </button>
    </div>

    <!-- Subtle gradient overlay at bottom -->
    <div
      class="absolute inset-x-0 bottom-0 h-12 pointer-events-none opacity-0 group-hover:opacity-100 transition-opacity duration-300"
      style="background: linear-gradient(to top, rgba(0, 0, 0, 0.5), transparent);"
    ></div>
  </div>

  <div class="min-w-0 px-0.5">
    <p
      class="text-sm font-medium truncate leading-snug mb-0.5 transition-colors duration-200"
      style="color: var(--text-primary);"
    >
      {album.name}
    </p>
    <p class="text-xs truncate leading-snug" style="color: var(--text-tertiary);">
      {album.artist}{album.year ? ` · ${album.year}` : ''}
    </p>
  </div>
</a>
