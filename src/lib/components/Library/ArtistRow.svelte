<script lang="ts">
  import type { ArtistRow } from '$lib/services/types';
  import Artwork from '$lib/components/Common/Artwork.svelte';

  let { artist }: { artist: ArtistRow } = $props();
</script>

<a
  href="/artist/{artist.id}"
  class="bg-transparent group flex items-center gap-4 p-3 rounded-xl transition-colors duration-fast hover:bg-[var(--track-row-bg-hover)]"
>
  <Artwork
    letterFallback={artist.name[0]?.toUpperCase()}
    fadeIn={false}
    className="w-12 h-12 rounded-full shrink-0 transition-transform duration-base group-hover:scale-105"
  />
  <div class="min-w-0">
    <!-- Truncated text keeps its full value on hover/focus (`title`). -->
    <p
      class="text-sm font-medium truncate leading-snug"
      style="color: var(--text-primary);"
      title={artist.name}
    >
      {artist.name}
    </p>
    {#if artist.album_count}
      <p
        class="meta truncate mt-0.5"
        style="color: var(--text-tertiary);"
        title="{artist.album_count} album{artist.album_count !== 1 ? 's' : ''}"
      >
        {artist.album_count} album{artist.album_count !== 1 ? 's' : ''}
      </p>
    {/if}
  </div>
</a>
