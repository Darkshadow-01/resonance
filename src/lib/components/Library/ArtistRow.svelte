<script lang="ts">
  import type { ArtistRow } from '$lib/services/types';

  let { artist }: { artist: ArtistRow } = $props();
</script>

<a
  href="/artist/{artist.id}"
  class="flex items-center gap-3 p-3 rounded-lg hover:bg-zinc-800/50 transition-colors"
>
  <div class="w-12 h-12 rounded-full bg-zinc-800 flex items-center justify-center shrink-0">
    <span class="text-lg font-semibold text-zinc-400">{artist.name[0]?.toUpperCase()}</span>
  </div>
  <div class="min-w-0">
    <p class="text-sm font-medium text-white truncate">{artist.name}</p>
    {#if artist.album_count}
      <p class="text-xs text-zinc-500">
        {artist.album_count} album{artist.album_count !== 1 ? 's' : ''}
      </p>
    {/if}
  </div>
</a>
