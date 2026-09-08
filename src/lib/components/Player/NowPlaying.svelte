<script lang="ts">
  import { player } from '$lib/stores/player.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import { formatDuration } from '$lib/utils/format';
  import {
    Play,
    Pause,
    SkipBack,
    SkipForward,
    Music,
  } from '@lucide/svelte';

  const coverUrl = $derived(
    player.currentTrack ? getCoverArtUrl(auth, player.currentTrack.cover_art, '100') : null,
  );
</script>

{#if player.currentTrack}
  <div
    class="fixed bottom-0 left-0 right-0 h-20 bg-zinc-900/95 backdrop-blur-xl border-t border-zinc-800/50 flex items-center px-6 gap-6 z-50"
  >
    <!-- Track Info -->
    <div class="flex items-center gap-4 w-1/3 min-w-0">
      <div
        class="w-12 h-12 bg-zinc-800 rounded-md overflow-hidden shrink-0 flex items-center justify-center"
      >
        {#if coverUrl}
          <img src={coverUrl} alt={player.currentTrack.title} class="w-full h-full object-cover" />
        {:else}
          <Music size={16} class="text-zinc-600" />
        {/if}
      </div>
      <div class="min-w-0">
        <p class="text-white font-medium text-sm truncate">{player.currentTrack.title}</p>
        <p class="text-zinc-400 text-xs truncate">{player.currentTrack.artist}</p>
      </div>
    </div>

    <!-- Controls -->
    <div class="flex flex-col items-center gap-2 w-1/3">
      <div class="flex items-center gap-4 text-zinc-300">
        <button
          onclick={() => player.playPrevious()}
          class="hover:text-white transition-colors"
          aria-label="Previous track"
        >
          <SkipBack size={18} />
        </button>

        <button
          onclick={() => player.togglePlay()}
          class="w-9 h-9 rounded-full bg-white text-zinc-950 flex items-center justify-center hover:scale-105 transition-transform"
          aria-label={player.isPlaying ? 'Pause' : 'Play'}
        >
          {#if player.isPlaying}
            <Pause size={16} fill="currentColor" />
          {:else}
            <Play size={16} fill="currentColor" />
          {/if}
        </button>

        <button
          onclick={() => player.playNext()}
          class="hover:text-white transition-colors"
          aria-label="Next track"
        >
          <SkipForward size={18} />
        </button>
      </div>

      <!-- Scrubber -->
      <div class="flex items-center gap-3 w-full max-w-md">
        <span class="text-xs text-zinc-500 tabular-nums w-10 text-right"
          >{formatDuration(player.currentTime)}</span
        >
        <input
          type="range"
          min="0"
          max={player.duration || 100}
          value={player.currentTime}
          oninput={(e) => player.seek(Number(e.currentTarget.value))}
          class="flex-1 h-1 bg-zinc-700 rounded-full appearance-none cursor-pointer [&::-webkit-slider-thumb]:appearance-none [&::-webkit-slider-thumb]:w-3 [&::-webkit-slider-thumb]:h-3 [&::-webkit-slider-thumb]:rounded-full [&::-webkit-slider-thumb]:bg-white"
        />
        <span class="text-xs text-zinc-500 tabular-nums w-10"
          >{formatDuration(player.duration)}</span
        >
      </div>
    </div>

    <!-- Volume -->
    <div class="flex items-center justify-end w-1/3">
      <div class="flex items-center gap-2 w-32">
        <svg
          xmlns="http://www.w3.org/2000/svg"
          width="16"
          height="16"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2"
          class="text-zinc-400"
          ><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5" /><path
            d="M15.54 8.46a5 5 0 0 1 0 7.07"
          /></svg
        >
        <input
          type="range"
          min="0"
          max="1"
          step="0.01"
          value={player.volume}
          oninput={(e) => player.setVolume(Number(e.currentTarget.value))}
          class="flex-1 h-1 bg-zinc-700 rounded-full appearance-none cursor-pointer [&::-webkit-slider-thumb]:appearance-none [&::-webkit-slider-thumb]:w-3 [&::-webkit-slider-thumb]:h-3 [&::-webkit-slider-thumb]:rounded-full [&::-webkit-slider-thumb]:bg-white"
        />
      </div>
    </div>
  </div>
{/if}
