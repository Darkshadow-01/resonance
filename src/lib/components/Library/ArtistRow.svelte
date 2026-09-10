<script lang="ts">
  import type { ArtistRow } from '$lib/services/types';

  let { artist }: { artist: ArtistRow } = $props();
</script>

<a
  href="/artist/{artist.id}"
  class="group flex items-center gap-4 p-3 rounded-xl transition-all duration-150"
  style="background: transparent;"
  onmouseenter={(e) => e.currentTarget.style.background = 'var(--track-row-bg-hover)'}
  onmouseleave={(e) => e.currentTarget.style.background = 'transparent'}
>
  <div
    class="w-12 h-12 rounded-full flex items-center justify-center shrink-0 transition-transform duration-200 group-hover:scale-105"
    style="background: var(--bg-elevated);"
  >
    <span
      class="text-lg font-semibold"
      style="color: var(--text-secondary);"
    >
      {artist.name[0]?.toUpperCase()}
    </span>
  </div>
  <div class="min-w-0">
    <p
      class="text-sm font-medium truncate leading-snug"
      style="color: var(--text-primary);"
    >
      {artist.name}
    </p>
    {#if artist.album_count}
      <p class="text-xs truncate mt-0.5" style="color: var(--text-tertiary);">
        {artist.album_count} album{artist.album_count !== 1 ? 's' : ''}
      </p>
    {/if}
  </div>
</a>
