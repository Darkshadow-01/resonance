<script lang="ts">
  import { player } from '$lib/stores/player.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import { formatDuration } from '$lib/utils/format';
  import { Play, Pause, SkipBack, SkipForward, Music } from '@lucide/svelte';

  let isDragging = $state(false);
  let dragTime = $state(0);

  const coverUrl = $derived(
    player.currentTrack ? getCoverArtUrl(auth, player.currentTrack.cover_art, '100') : null,
  );

  const displayTime = $derived(isDragging ? dragTime : player.currentTime);

  const bufferedPercents = $derived.by(() => {
    if (!player.duration || player.buffered.length === 0) return [];
    return player.buffered.map((range) => ({
      start: (range.start / player.duration) * 100,
      end: (range.end / player.duration) * 100,
    }));
  });
</script>

{#if player.currentTrack}
  <div
    class="fixed bottom-0 left-0 right-0 h-20 flex items-center px-6 gap-6 z-50"
    style="background: var(--player-bg); border-top: 1px solid var(--player-border); backdrop-filter: blur(20px);"
  >
    <!-- Track Info -->
    <div class="flex items-center gap-4 w-1/3 min-w-0">
      <div
        class="w-12 h-12 rounded-lg overflow-hidden shrink-0 flex items-center justify-center"
        style="background: var(--bg-elevated);"
      >
        {#if coverUrl}
          <img src={coverUrl} alt={player.currentTrack.title} class="w-full h-full object-cover" />
        {:else}
          <Music size={16} style="color: var(--text-muted);" />
        {/if}
      </div>
      <div class="min-w-0">
        <p class="font-medium text-sm truncate" style="color: var(--player-text);">
          {player.currentTrack.title}
        </p>
        <p class="text-xs truncate" style="color: var(--player-text-secondary);">
          {player.currentTrack.artist}
        </p>
      </div>
    </div>

    <!-- Controls -->
    <div class="flex flex-col items-center gap-2 w-1/3">
      <div class="flex items-center gap-4" style="color: var(--text-secondary);">
        <button
          onclick={() => player.playPrevious()}
          class="transition-colors duration-150"
          style="color: inherit;"
          onmouseenter={(e) => (e.currentTarget.style.color = 'var(--text-primary)')}
          onmouseleave={(e) => (e.currentTarget.style.color = 'var(--text-secondary)')}
          aria-label="Previous track"
        >
          <SkipBack size={18} />
        </button>

        <button
          onclick={() => player.togglePlay()}
          class="w-9 h-9 rounded-full flex items-center justify-center transition-transform duration-150 hover:scale-105 active:scale-95"
          style="background: var(--color-white); color: var(--color-zinc-950);"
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
          class="transition-colors duration-150"
          style="color: inherit;"
          onmouseenter={(e) => (e.currentTarget.style.color = 'var(--text-primary)')}
          onmouseleave={(e) => (e.currentTarget.style.color = 'var(--text-secondary)')}
          aria-label="Next track"
        >
          <SkipForward size={18} />
        </button>
      </div>

      <!-- Scrubber -->
      <div class="flex items-center gap-3 w-full max-w-md">
        <span class="text-xs tabular-nums w-10 text-right" style="color: var(--text-muted);">
          {formatDuration(displayTime)}
        </span>
        <div class="relative flex-1 h-1">
          {#each bufferedPercents as range (range.start)}
            <div
              class="absolute top-0 h-full"
              style="background: var(--color-white); opacity: 0.3; left: {range.start}%; width: {range.end -
                range.start}%;"
            ></div>
          {/each}
          <input
            type="range"
            min="0"
            max={player.duration || 100}
            value={isDragging ? dragTime : player.currentTime}
            onpointerdown={() => {
              isDragging = true;
            }}
            oninput={(e) => {
              const val = Number(e.currentTarget.value);
              dragTime = val;
              player.seek(val);
            }}
            onpointerup={() => {
              isDragging = false;
            }}
            onlostpointercapture={() => {
              isDragging = false;
            }}
            class="absolute inset-0 w-full h-full rounded-full appearance-none cursor-pointer"
            style="background: var(--range-track);"
          />
        </div>
        <span class="text-xs tabular-nums w-10" style="color: var(--text-muted);">
          {formatDuration(player.duration)}
        </span>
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
          style="color: var(--text-tertiary);"
        >
          <polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5" />
          <path d="M15.54 8.46a5 5 0 0 1 0 7.07" />
        </svg>
        <input
          type="range"
          min="0"
          max="1"
          step="0.01"
          value={player.volume}
          oninput={(e) => player.setVolume(Number(e.currentTarget.value))}
          class="flex-1 h-1 rounded-full appearance-none cursor-pointer"
          style="background: var(--range-track);"
        />
      </div>
    </div>
  </div>
{/if}
