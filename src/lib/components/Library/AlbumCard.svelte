<script lang="ts">
  import type { AlbumRow } from '$lib/services/types';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import { downloadAlbumTracks } from '$lib/services/download';
  import { formatAlbumDate } from '$lib/utils/format';
  import { CloudDownload, Check, Disc3 } from '@lucide/svelte';
  import StarButton from '$lib/components/Common/StarButton.svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';

  let { album, showDate = false }: { album: AlbumRow; showDate?: boolean } = $props();
  let isDownloading = $state(false);

  const coverUrl = $derived(getCoverArtUrl(auth, album.cover_art, '300'));
  const createdLabel = $derived(showDate ? formatAlbumDate(album.created) : '');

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

<article
  class="group relative flex flex-col w-full min-w-0 rounded-[var(--album-card-radius)] border border-[color:var(--album-card-border)] group-hover:border-[color:var(--album-card-border-hover)] transition-colors duration-200 ease-out hover:bg-[var(--album-card-bg-hover)]"
>
  <a
    href="/album/{album.id}"
    class="block focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] focus-visible:ring-offset-2 focus-visible:ring-offset-[var(--bg)] rounded-[var(--album-card-radius)]"
    aria-label="Open album {album.name} by {album.artist}"
  >
    <div class="relative mb-2.5 overflow-hidden rounded-[var(--artwork-radius)]">
      <Artwork
        src={coverUrl}
        alt=""
        fallbackIcon={Disc3}
        className="aspect-square rounded-[var(--artwork-radius)] transition-transform duration-300 group-hover:scale-[1.04]"
        showGradient
      />

      <!-- Hover star overlay (inside link for accessibility) -->
      <div
        class="absolute top-2 right-2 z-20 opacity-0 group-hover:opacity-100 transition-all duration-200"
      >
        <div
          class="flex items-center justify-center p-1.5 rounded-full"
          style="background: rgba(0, 0, 0, 0.55); border: 1px solid rgba(255, 255, 255, 0.1);"
        >
          <!-- No 44px touch floor here (class=""): the star is hover-gated and
               sits *inside the card link*, so a halo would turn the card's
               top-right corner into an invisible favourite trigger and steal
               taps meant to open the album. -->
          <StarButton id={album.id} type="album" starred={!!album.starred} class="" />
        </div>
      </div>
    </div>

    <div class="min-w-0 px-0.5">
      <h3 class="text-sm font-medium truncate leading-snug" style="color: var(--album-card-text);">
        {album.name}
      </h3>
      <p
        class="text-xs truncate leading-snug mt-0.5"
        style="color: var(--album-card-text-secondary);"
      >
        {album.artist}{album.year ? ` · ${album.year}` : ''}
      </p>
      {#if createdLabel}
        <p class="text-xs truncate leading-snug mt-0.5" style="color: var(--text-tertiary);">
          {createdLabel}
        </p>
      {/if}
    </div>
  </a>

  <!-- Download button outside link -->
  <div
    class="absolute top-2 left-2 z-20 opacity-0 group-hover:opacity-100 transition-all duration-200"
  >
    <button
      onclick={downloadAlbum}
      disabled={isDownloading}
      class="p-2 rounded-full transition-all disabled:opacity-50"
      style="background: rgba(0, 0, 0, 0.55); border: 1px solid rgba(255, 255, 255, 0.1); color: var(--text-primary);"
      aria-label="Download album {album.name}"
    >
      {#if isDownloading}
        <Check size={14} style="color: var(--success-light);" />
      {:else}
        <CloudDownload size={14} />
      {/if}
    </button>
  </div>
</article>
