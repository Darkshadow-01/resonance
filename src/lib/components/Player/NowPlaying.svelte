<script lang="ts">
  import { player } from '$lib/stores/player.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import { formatDuration } from '$lib/utils/format';
  import { Play, Pause, SkipBack, SkipForward, Music } from '@lucide/svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';

  let { isMobile = false }: { isMobile?: boolean } = $props();

  let isDragging = $state(false);
  let dragTime = $state(0);

  const coverUrl = $derived(
    player.currentTrack ? getCoverArtUrl(auth, player.currentTrack.cover_art, '120') : null,
  );

  const displayTime = $derived(isDragging ? dragTime : player.currentTime);

  const progressPercent = $derived.by(() => {
    if (!player.duration) return 0;
    return (displayTime / player.duration) * 100;
  });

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
    class="fixed left-0 right-0 z-50"
    style="background: var(--player-bg); border-top: 1px solid var(--player-border); {isMobile
      ? 'bottom: calc(5.5rem + env(safe-area-inset-bottom, 0px));'
      : 'bottom: 0;'}"
  >
    <!-- Progress bar at top of player -->
    <div
      class="relative w-full cursor-pointer group py-1.5 -my-1.5"
      style="touch-action: none;"
      role="slider"
      tabindex="0"
      aria-label="Seek"
      aria-valuenow={Math.round(progressPercent)}
      aria-valuemin={0}
      aria-valuemax={100}
      onpointerdown={(e) => {
        isDragging = true;
        const rect = e.currentTarget.getBoundingClientRect();
        const pct = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
        dragTime = pct * player.duration;
        e.currentTarget.setPointerCapture?.(e.pointerId);
      }}
      onpointermove={(e) => {
        if (!isDragging) return;
        const rect = e.currentTarget.getBoundingClientRect();
        const pct = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
        dragTime = pct * player.duration;
      }}
      onpointerup={() => {
        if (isDragging) player.seek(dragTime);
        isDragging = false;
      }}
      onlostpointercapture={() => {
        if (isDragging) player.seek(dragTime);
        isDragging = false;
      }}
      onkeydown={(e) => {
        if (e.key === 'ArrowRight') player.seek(Math.min(player.currentTime + 5, player.duration));
        else if (e.key === 'ArrowLeft') player.seek(Math.max(player.currentTime - 5, 0));
      }}
    >
      <div
        class="relative w-full"
        style="background: var(--range-track); {isMobile ? 'height: 2px;' : 'height: 3px;'}"
      >
        <!-- Buffered -->
        {#each bufferedPercents as range (range.start)}
          <div
            class="absolute top-0 h-full"
            style="background: rgba(255,255,255,0.15); left: {range.start}%; width: {range.end -
              range.start}%;"
          ></div>
        {/each}
        <!-- Progress fill -->
        <div
          class="absolute left-0 top-0 h-full transition-none"
          style="background: var(--accent); width: {progressPercent}%;"
        ></div>
        <!-- Hover thumb (desktop only) -->
        {#if !isMobile}
          <div
            class="absolute top-1/2 -translate-y-1/2 w-3 h-3 rounded-full opacity-0 group-hover:opacity-100 transition-opacity duration-100"
            style="background: var(--accent); left: calc({progressPercent}% - 6px); box-shadow: 0 0 6px rgba(232,164,58,0.4);"
          ></div>
        {/if}
      </div>
    </div>

    {#if isMobile}
      <!-- Mobile: compact layout -->
      <div class="flex items-center h-14 px-3 gap-3">
        <!-- Track info -->
        <div class="flex items-center gap-3 flex-1 min-w-0">
          <Artwork
            src={coverUrl}
            alt={player.currentTrack.title}
            fallbackIcon={Music}
            fadeIn={false}
            className="w-10 h-10 rounded-lg shrink-0 shadow-md"
          />
          <div class="min-w-0">
            <p
              class="text-sm font-medium truncate leading-snug"
              style="color: var(--text-primary);"
            >
              {player.currentTrack.title}
            </p>
            <p class="text-xs truncate leading-snug mt-0.5" style="color: var(--text-tertiary);">
              {player.currentTrack.artist}
            </p>
          </div>
        </div>

        <!-- Controls — 44px touch overlays; halos (5px + 2px) fit inside the
             8px gap, so prev/play/next can't steal each other's taps. -->
        <div class="flex items-center gap-2" style="color: var(--text-secondary);">
          <button
            onclick={() => player.playPrevious()}
            class="p-2 transition-colors duration-100 touch-44"
            style="color: inherit;"
            aria-label="Previous track"
          >
            <SkipBack size={18} fill="currentColor" />
          </button>

          <button
            onclick={() => player.togglePlay()}
            class="w-10 h-10 rounded-full flex items-center justify-center transition-all duration-100 active:scale-90 btn-primary touch-44"
            aria-label={player.isPlaying ? 'Pause' : 'Play'}
          >
            {#if player.isPlaying}
              <Pause size={18} fill="currentColor" />
            {:else}
              <Play size={18} fill="currentColor" class="ml-0.5" />
            {/if}
          </button>

          <button
            onclick={() => player.playNext()}
            class="p-2 transition-colors duration-100 touch-44"
            style="color: inherit;"
            aria-label="Next track"
          >
            <SkipForward size={18} fill="currentColor" />
          </button>
        </div>
      </div>
    {:else}
      <!-- Desktop: full layout -->
      <div class="flex items-center h-16 px-4 gap-4">
        <!-- Track info -->
        <div class="flex items-center gap-3 w-1/4 min-w-0">
          <Artwork
            src={coverUrl}
            alt={player.currentTrack.title}
            fallbackIcon={Music}
            fadeIn={false}
            className="w-11 h-11 rounded-lg shrink-0 shadow-md"
          />
          <div class="min-w-0">
            <p
              class="text-sm font-medium truncate leading-snug"
              style="color: var(--text-primary);"
            >
              {player.currentTrack.title}
            </p>
            <p class="text-xs truncate leading-snug mt-0.5" style="color: var(--text-tertiary);">
              {player.currentTrack.artist}
            </p>
          </div>
        </div>

        <!-- Controls -->
        <div class="flex flex-col items-center gap-1 flex-1">
          <div class="flex items-center gap-5" style="color: var(--text-secondary);">
            <button
              onclick={() => player.playPrevious()}
              class="transition-colors duration-100 hover:text-[var(--text-primary)]"
              style="color: inherit;"
              aria-label="Previous track"
            >
              <SkipBack size={16} fill="currentColor" />
            </button>

            <button
              onclick={() => player.togglePlay()}
              class="w-9 h-9 rounded-full flex items-center justify-center transition-all duration-100 hover:scale-105 active:scale-95 btn-primary"
              aria-label={player.isPlaying ? 'Pause' : 'Play'}
            >
              {#if player.isPlaying}
                <Pause size={15} fill="currentColor" />
              {:else}
                <Play size={15} fill="currentColor" class="ml-0.5" />
              {/if}
            </button>

            <button
              onclick={() => player.playNext()}
              class="transition-colors duration-100 hover:text-[var(--text-primary)]"
              style="color: inherit;"
              aria-label="Next track"
            >
              <SkipForward size={16} fill="currentColor" />
            </button>
          </div>
        </div>

        <!-- Volume + Time — content-sized (`shrink-0`): a fixed `w-1/4` was
             ~136px at 768px while the two .meta times + w-24 slider need ~182px,
             so the group squeezed the controls column. -->
        <div class="flex shrink-0 items-center justify-end gap-3">
          <span class="meta" style="color: var(--text-muted);">
            {formatDuration(displayTime)}
          </span>

          <div class="flex items-center gap-2 w-24">
            <svg
              xmlns="http://www.w3.org/2000/svg"
              width="14"
              height="14"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="2"
              style="color: var(--text-muted);"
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
              aria-label="Volume"
            />
          </div>

          <span class="meta" style="color: var(--text-muted);">
            {formatDuration(player.duration)}
          </span>
        </div>
      </div>
    {/if}
  </div>
{/if}
