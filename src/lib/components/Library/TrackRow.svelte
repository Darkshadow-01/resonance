<script lang="ts">
  import type { TrackRow } from '$lib/services/types';
  import { player } from '$lib/stores/player.svelte';
  import { downloads } from '$lib/stores/downloads.svelte';
  import { getCoverArtUrl, handleImageError } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import { formatDuration } from '$lib/utils/format';
  import { Music, CloudCheck } from '@lucide/svelte';

  let {
    track,
    index,
    queue = [],
  }: { track: TrackRow; index?: number; queue?: TrackRow[] } = $props();

  const isCurrent = $derived(player.currentTrack?.id === track.id);
  const coverUrl = $derived(getCoverArtUrl(auth, track.cover_art, '100'));
  const isDownloaded = $derived(downloads.downloadedTracks.some((t) => t.track_id === track.id));
</script>

<button
  onclick={() => player.playTrack(track, queue.length > 0 ? queue : [track])}
  class="group grid grid-cols-[auto_1fr_auto] gap-4 px-4 py-3 rounded-lg hover:bg-zinc-800/50 transition-colors text-left items-center w-full {isCurrent
    ? 'bg-zinc-800/30'
    : ''}"
  aria-label="Play {track.title}"
>
  <div
    class="w-8 text-center text-sm {isCurrent
      ? 'text-blue-500 font-medium'
      : 'text-zinc-500 group-hover:text-white'}"
  >
    {#if isCurrent && player.isPlaying}
      <svg
        xmlns="http://www.w3.org/2000/svg"
        width="16"
        height="16"
        viewBox="0 0 24 24"
        fill="currentColor"
        class="mx-auto"
        ><rect x="6" y="4" width="4" height="16" /><rect x="14" y="4" width="4" height="16" /></svg
      >
    {:else}
      {index !== undefined ? index + 1 : track.track || '—'}
    {/if}
  </div>
  <div class="min-w-0 flex items-center gap-3">
    <div
      class="w-9 h-9 rounded bg-zinc-800 overflow-hidden shrink-0 flex items-center justify-center"
    >
      {#if coverUrl}
        <img
          src={coverUrl}
          alt={track.title}
          class="w-full h-full object-cover"
          loading="lazy"
          onerror={handleImageError}
        />
      {:else}
        <Music size={14} class="text-zinc-600" />
      {/if}
    </div>
    <div class="min-w-0">
      <p class="text-sm truncate {isCurrent ? 'text-blue-500 font-medium' : 'text-white'}">
        {track.title}
      </p>
      <p class="text-xs text-zinc-500 truncate">{track.artist || ''}</p>
    </div>
    {#if isDownloaded}
      <CloudCheck size={14} class="text-emerald-400 shrink-0" />
    {/if}
  </div>
  <span class="text-sm text-zinc-500 tabular-nums">{formatDuration(track.duration)}</span>
</button>
