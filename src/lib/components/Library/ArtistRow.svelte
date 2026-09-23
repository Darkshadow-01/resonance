<script lang="ts">
  import type { ArtistRow } from '$lib/services/types';
  import Artwork from '$lib/components/Common/Artwork.svelte';

  let { artist }: { artist: ArtistRow } = $props();
</script>

<a
  href="/artist/{artist.id}"
  class="group flex items-center gap-4 p-3 rounded-xl transition-all duration-150 hover:bg-[var(--track-row-bg-hover)]"
  style="background: transparent;"
>
  <Artwork
    letterFallback={artist.name[0]?.toUpperCase()}
    fadeIn={false}
    className="w-12 h-12 rounded-full shrink-0 transition-transform duration-200 group-hover:scale-105"
  />
  <div class="min-w-0">
    <p class="text-sm font-medium truncate leading-snug" style="color: var(--text-primary);">
      {artist.name}
    </p>
    {#if artist.album_count}
      <p class="text-xs truncate mt-0.5" style="color: var(--text-tertiary);">
        {artist.album_count} album{artist.album_count !== 1 ? 's' : ''}
      </p>
    {/if}
  </div>
</a>
