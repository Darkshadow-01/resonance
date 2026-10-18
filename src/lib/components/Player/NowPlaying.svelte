<script lang="ts">
  import { player } from '$lib/stores/player.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import { formatDuration } from '$lib/utils/format';
  import { applySeekKeys } from '$lib/utils/seek_keys';
  import { Play, Pause, SkipBack, SkipForward, ChevronUp, Music } from '@lucide/svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';
  import VolumeControl from './VolumeControl.svelte';

  let {
    isMobile = false,
    onExpand,
  }: {
    isMobile?: boolean;
    /** Opens the full player with the expand control as the focus-restoration
     *  anchor. Receives the element directly rather than the event, because a
     *  dispatched event's `currentTarget` is reset to null once dispatch ends. */
    onExpand: (trigger: HTMLElement) => void;
  } = $props();

  // Only one expand control renders at a time (mobile vs desktop layout),
  // so a single binding is unambiguous. Typed `HTMLElement` (not the narrower
  // `HTMLButtonElement`) because that is the type `onExpand` takes and the
  // DOM global this file's lint config allows.
  let expandBtn: HTMLElement | null = $state(null);

  let isDragging = $state(false);
  let dragTime = $state(0);

  const coverUrl = $derived(
    player.currentTrack ? getCoverArtUrl(auth, player.currentTrack.cover_art, '120') : null,
  );

  const displayTime = $derived(isDragging ? dragTime : player.currentTime);

  /**
   * The unavailable-volume explanation lives in `VolumeControl` (ticket 42),
   * which owns the slider markup and both platform paths. `idPrefix="dock"`
   * keeps its `aria-describedby` target distinct from the full player's.
   */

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

<!-- A track change is announced (item 9 of the launch review): the dock is the
     one always-present surface while audio plays, and re-reading the title by
     eye is not available to a screen-reader user. Mounted unconditionally, and
     outside the `{#if}` below, because a live region created *with* its content
     is not reliably announced — only a change to an existing region is. -->
<div class="sr-only" role="status" aria-live="polite">
  {player.currentTrack
    ? `Now playing: ${player.currentTrack.title}${
        player.currentTrack.artist ? ` by ${player.currentTrack.artist}` : ''
      }`
    : ''}
</div>

{#if player.currentTrack}
  <div
    class="glass fixed left-0 right-0 z-50"
    style="border-top: var(--border-w) solid var(--glass-border); {isMobile
      ? 'bottom: calc(5.5rem + env(safe-area-inset-bottom, 0));'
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
      aria-valuetext="{formatDuration(displayTime)} of {formatDuration(player.duration)}"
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
        // The slider owns its keys: consume them so the page does not scroll
        // instead of seeking (see applySeekKeys).
        if (applySeekKeys(e, (t) => player.seek(t), player.currentTime, player.duration)) {
          e.preventDefault();
        }
      }}
    >
      <div class="relative w-full h-0.5" style="background: var(--range-track);">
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
            class="absolute top-1/2 -translate-x-1/2 -translate-y-1/2 w-3 h-3 rounded-full opacity-0 group-hover:opacity-100 transition-opacity duration-fast"
            style="background: var(--accent); left: {progressPercent}%; box-shadow: var(--range-thumb-glow);"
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
              title={player.currentTrack.title}
            >
              {player.currentTrack.title}
            </p>
            <p
              class="text-xs truncate leading-snug mt-0.5"
              style="color: var(--text-tertiary);"
              title={player.currentTrack.artist}
            >
              {player.currentTrack.artist}
            </p>
          </div>
        </div>

        <!-- Controls — 44px touch overlays; halos (5px + 2px) fit inside the
             8px gap, so prev/play/next can't steal each other's taps. -->
        <div class="flex items-center gap-2" style="color: var(--text-secondary);">
          <button
            onclick={() => player.playPrevious()}
            class="p-2 transition-colors duration-fast touch-44"
            style="color: inherit;"
            aria-label="Previous track"
          >
            <SkipBack size={18} fill="currentColor" />
          </button>

          <button
            onclick={() => player.togglePlay()}
            class="w-10 h-10 rounded-full flex items-center justify-center active:scale-90 btn btn-primary touch-44"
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
            class="p-2 transition-colors duration-fast touch-44"
            style="color: inherit;"
            aria-label="Next track"
          >
            <SkipForward size={18} fill="currentColor" />
          </button>

          <button
            bind:this={expandBtn}
            onclick={() => expandBtn && onExpand(expandBtn)}
            class="p-2 transition-colors duration-fast hover:text-[var(--text-primary)] touch-44"
            style="color: inherit;"
            aria-label="Open full player"
          >
            <ChevronUp size={18} />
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
              title={player.currentTrack.title}
            >
              {player.currentTrack.title}
            </p>
            <p
              class="text-xs truncate leading-snug mt-0.5"
              style="color: var(--text-tertiary);"
              title={player.currentTrack.artist}
            >
              {player.currentTrack.artist}
            </p>
          </div>
        </div>

        <!-- Controls -->
        <div class="flex flex-col items-center gap-1 flex-1">
          <div class="flex items-center gap-5" style="color: var(--text-secondary);">
            <button
              onclick={() => player.playPrevious()}
              class="transition-colors duration-fast hover:text-[var(--text-primary)]"
              style="color: inherit;"
              aria-label="Previous track"
            >
              <SkipBack size={16} fill="currentColor" />
            </button>

            <button
              onclick={() => player.togglePlay()}
              class="w-9 h-9 rounded-full flex items-center justify-center hover:scale-105 active:scale-95 btn btn-primary"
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
              class="transition-colors duration-fast hover:text-[var(--text-primary)]"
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

          <!-- Shared control (ticket 42) — `dock` scopes its described-by id. -->
          <VolumeControl idPrefix="dock" />

          <span class="meta" style="color: var(--text-muted);">
            {formatDuration(player.duration)}
          </span>
        </div>

        <button
          bind:this={expandBtn}
          onclick={() => expandBtn && onExpand(expandBtn)}
          class="p-2 rounded-full transition-colors duration-fast hover:bg-white/[0.06] hover:text-[var(--text-primary)]"
          style="color: var(--text-secondary);"
          aria-label="Open full player"
        >
          <ChevronUp size={18} />
        </button>
      </div>
    {/if}
  </div>
{/if}
