<script lang="ts">
  import { player } from '$lib/stores/player.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import { formatDuration } from '$lib/utils/format';
  import { X, Music } from '@lucide/svelte';

  function removeFromQueue(index: number) {
    player.removeFromQueue(index);
  }
</script>

<div class="w-full max-w-md mx-auto h-full flex flex-col">
  <div class="flex items-center justify-between mb-4">
    <h3 class="text-lg font-bold">Up Next</h3>
    <span class="text-sm text-zinc-500">{player.queue.length} tracks</span>
  </div>

  {#if player.queue.length === 0}
    <div class="flex-1 flex flex-col items-center justify-center text-zinc-600">
      <Music size={32} class="mb-3" />
      <p class="text-sm">Queue is empty</p>
    </div>
  {:else}
    <div class="flex-1 overflow-y-auto space-y-0.5 min-h-0">
      {#each player.queue as track, i (track.id + '-' + i)}
        {@const isCurrent = player.currentTrack?.id === track.id}
        {@const trackCover = getCoverArtUrl(auth, track.cover_art, '60')}
        <div
          class="flex items-center gap-3 p-2 rounded-lg {isCurrent
            ? 'bg-zinc-800/50'
            : 'hover:bg-zinc-800/30'} transition-colors group"
        >
          <div class="w-6 text-center">
            {#if isCurrent && player.isPlaying}
              <div class="flex items-center justify-center gap-0.5">
                <div class="w-0.5 h-3 bg-blue-500 rounded-full animate-pulse"></div>
                <div
                  class="w-0.5 h-4 bg-blue-500 rounded-full animate-pulse"
                  style="animation-delay: 0.15s"
                ></div>
                <div
                  class="w-0.5 h-2 bg-blue-500 rounded-full animate-pulse"
                  style="animation-delay: 0.3s"
                ></div>
              </div>
            {:else}
              <span class="text-xs text-zinc-500">{i + 1}</span>
            {/if}
          </div>

          <div
            class="w-9 h-9 rounded bg-zinc-800 overflow-hidden shrink-0 flex items-center justify-center"
          >
            {#if trackCover}
              <img src={trackCover} alt="" class="w-full h-full object-cover" loading="lazy" />
            {:else}
              <Music size={12} class="text-zinc-600" />
            {/if}
          </div>

          <button
            onclick={() => player.playQueuedTrack(track, player.queue)}
            class="flex-1 min-w-0 text-left"
          >
            <p class="text-sm truncate {isCurrent ? 'text-blue-400 font-medium' : 'text-white'}">
              {track.title}
            </p>
            <p class="text-xs text-zinc-500 truncate">{track.artist || ''}</p>
          </button>

          <span class="text-xs text-zinc-600 tabular-nums shrink-0"
            >{formatDuration(track.duration)}</span
          >

          <button
            onclick={() => removeFromQueue(i)}
            class="opacity-0 group-hover:opacity-100 text-zinc-500 hover:text-white transition-all shrink-0"
            aria-label="Remove from queue"
          >
            <X size={14} />
          </button>
        </div>
      {/each}
    </div>
  {/if}
</div>
