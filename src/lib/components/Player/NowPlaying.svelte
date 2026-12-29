<script lang="ts">
  import { player } from '$lib/stores/player.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import { formatDuration } from '$lib/utils/format';
  import { applySeekKeys } from '$lib/utils/seek_keys';
  import {
    Play,
    Pause,
    SkipBack,
    SkipForward,
    ChevronUp,
    Music,
    PanelRight,
    Radio,
  } from '@lucide/svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';
  import VolumeControl from './VolumeControl.svelte';
  import SignalPathPopover from './SignalPathPopover.svelte';
  import { companion } from '$lib/stores/companion.svelte';
  import { formatSignalLine, parseTrackAudioFormat } from '$lib/services/audioQuality';
  import { acoustic } from '$lib/stores/acoustic.svelte';

  let {
    isMobile = false,
    dockPosition = 'bottom',
    onExpand,
  }: {
    isMobile?: boolean;
    dockPosition?: 'bottom' | 'top';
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
  let outputBtn: HTMLElement | null = $state(null);
  let showOutputPopover = $state(false);

  let isDragging = $state(false);
  let dragTime = $state(0);

  const coverUrl = $derived(
    player.currentTrack ? getCoverArtUrl(auth, player.currentTrack.cover_art, '120') : null,
  );
  const trackFormat = $derived(
    player.liveTrackFormat ??
      parseTrackAudioFormat(player.getTrackMeta?.(player.currentTrack?.id) ?? null),
  );
  const signalLine = $derived(
    formatSignalLine(trackFormat, {
      kind: player.controllerKind,
      outputRate: acoustic.deviceInfo?.sampleRate ?? null,
    }),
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
    data-tour="player-dock"
    class="glass transition-[transform,box-shadow,background-color] duration-300 ease-[cubic-bezier(0.16,1,0.3,1)] {isMobile
      ? 'glass-liquid-pill fixed left-3 right-3 z-50 rounded-full overflow-hidden'
      : 'lg-dock @container pointer-events-auto relative w-full max-w-[60rem] mx-auto rounded-2xl overflow-visible'}"
    style={isMobile ? 'bottom: calc(3.875rem + env(safe-area-inset-bottom, 0));' : undefined}
  >
    <!-- Progress bar (top on desktop pill, tucked cleanly inside bottom curve on mobile capsule) -->
    <div
      class={isMobile
        ? 'absolute inset-x-5 bottom-0 z-10 cursor-pointer h-2 flex items-end'
        : 'relative w-full cursor-pointer group py-1.5 -my-1.5 px-4'}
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
      <div
        class="relative w-full h-0.5 rounded-full overflow-hidden"
        style="background: var(--range-track);"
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
            class="absolute top-1/2 -translate-x-1/2 -translate-y-1/2 w-3 h-3 rounded-full opacity-0 group-hover:opacity-100 transition-opacity duration-fast"
            style="background: var(--accent); left: {progressPercent}%; box-shadow: var(--range-thumb-glow);"
          ></div>
        {/if}
      </div>
    </div>

    {#if isMobile}
      <!-- Mobile: floating Liquid Glass mini capsule -->
      <div class="flex items-center h-[3.25rem] pl-2 pr-1.5 gap-2">
        <!-- Track info -->
        <button
          type="button"
          bind:this={expandBtn}
          onclick={(e) => onExpand(e.currentTarget)}
          class="flex items-center gap-2.5 flex-1 min-w-0 min-h-11 rounded-full pr-1 text-left cursor-pointer"
          aria-label="Open full player, {player.currentTrack.title}, {player.currentTrack.artist}"
          title="Open full player for {player.currentTrack.title}"
        >
          <Artwork
            src={coverUrl}
            alt={player.currentTrack.title}
            fallbackIcon={Music}
            fadeIn={false}
            className="w-9 h-9 rounded-full shrink-0 shadow-md"
          />
          <div class="min-w-0 flex-1">
            <p
              class="text-sm font-semibold truncate leading-tight"
              style="color: var(--text-primary);"
              title={player.currentTrack.title}
            >
              {player.currentTrack.title}
            </p>
            <p
              class="text-xs truncate leading-tight mt-0.5"
              style="color: var(--text-secondary);"
              title={player.currentTrack.artist}
            >
              {player.currentTrack.artist}
            </p>
          </div>
        </button>

        <!-- Controls — real >=44px tap targets -->
        <div class="flex items-center gap-0.5 shrink-0" style="color: var(--text-primary);">
          <button
            type="button"
            onclick={() => player.togglePlay()}
            class="w-11 h-11 shrink-0 rounded-full flex items-center justify-center active:scale-90 transition-transform duration-fast hover:bg-white/10"
            style="color: var(--text-primary);"
            aria-label={player.isPlaying ? 'Pause' : 'Play'}
          >
            {#if player.isPlaying}
              <Pause size={19} fill="currentColor" />
            {:else}
              <Play size={19} fill="currentColor" class="ml-0.5" />
            {/if}
          </button>

          <button
            type="button"
            onclick={() => player.playNext()}
            class="w-11 h-11 shrink-0 rounded-full flex items-center justify-center active:scale-90 transition-transform duration-fast hover:bg-white/10"
            style="color: var(--text-primary);"
            aria-label="Next track"
          >
            <SkipForward size={19} fill="currentColor" />
          </button>
        </div>
      </div>
    {:else}
      <!-- Desktop & Tablet: Floating Glass Pill Dock -->
      <div
        class="flex items-center justify-between gap-3 h-16 px-4 @[46rem]:grid @[46rem]:grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)] @[46rem]:gap-4"
      >
        <!-- Track info -->
        <div class="flex items-center gap-3 min-w-0 flex-1 @[46rem]:flex-none">
          <Artwork
            src={coverUrl}
            alt={player.currentTrack.title}
            fallbackIcon={Music}
            fadeIn={false}
            className="w-11 h-11 rounded-lg shrink-0 shadow-md"
          />
          <div class="min-w-0 flex-1">
            <p
              class="text-sm font-medium truncate leading-snug"
              style="color: var(--text-primary);"
              title={player.currentTrack.title}
            >
              {player.currentTrack.title}
            </p>
            <div class="flex items-center gap-1.5 mt-0.5 min-w-0">
              <p
                class="text-xs truncate leading-snug"
                style="color: var(--text-tertiary);"
                title={player.currentTrack.artist}
              >
                {player.currentTrack.artist}
              </p>
              {#if player.isJukeboxActive}
                <span class="hidden @[46rem]:inline meta shrink-0 text-[var(--color-teal-400)]">
                  · Jukebox · Server
                </span>
              {:else if signalLine}
                <span
                  class="hidden @[46rem]:inline meta shrink-0 truncate max-w-[18rem] text-[var(--text-muted)]"
                  title={trackFormat.detailLabel}
                >
                  · {signalLine}
                </span>
              {/if}
            </div>
          </div>
        </div>

        <!-- Transport Controls -->
        <div
          class="flex items-center justify-center gap-3.5 shrink-0 @[46rem]:gap-5 @[46rem]:justify-self-center"
          style="color: var(--text-secondary);"
        >
          <button
            onclick={() => player.playPrevious()}
            class="w-8 h-8 rounded-full flex items-center justify-center transition-colors duration-fast hover:bg-[var(--track-row-bg-hover)] hover:text-[var(--text-primary)]"
            style="color: inherit;"
            aria-label="Previous track"
          >
            <SkipBack size={16} fill="currentColor" />
          </button>

          <button
            onclick={() => player.togglePlay()}
            class="w-9 h-9 p-0 shrink-0 rounded-full flex items-center justify-center hover:scale-105 active:scale-95 btn btn-primary"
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
            class="w-8 h-8 rounded-full flex items-center justify-center transition-colors duration-fast hover:bg-[var(--track-row-bg-hover)] hover:text-[var(--text-primary)]"
            style="color: inherit;"
            aria-label="Next track"
          >
            <SkipForward size={16} fill="currentColor" />
          </button>
        </div>

        <!-- Time + Volume + Utilities -->
        <div class="flex shrink-0 items-center justify-end gap-2.5 @[46rem]:justify-self-end">
          <div
            class="flex items-center gap-1 meta tabular-nums whitespace-nowrap text-[var(--text-secondary)]"
          >
            <span>{formatDuration(displayTime)}</span>
            <span aria-hidden="true" class="text-[var(--text-tertiary)]">/</span>
            <span class="text-[var(--text-tertiary)]">{formatDuration(player.duration)}</span>
          </div>

          <span aria-hidden="true" class="hidden @[40rem]:block h-4 w-px bg-[var(--border-subtle)]"
          ></span>

          <!-- Shared control (ticket 42) — `dock` scopes its described-by id. -->
          <VolumeControl idPrefix="dock" className="hidden @[40rem]:flex items-center gap-2 w-24" />

          <span aria-hidden="true" class="h-4 w-px bg-[var(--border-subtle)]"></span>

          <div class="relative flex items-center gap-1">
            <button
              bind:this={outputBtn}
              type="button"
              onclick={() => (showOutputPopover = !showOutputPopover)}
              class="w-8 h-8 rounded-full flex items-center justify-center transition-colors duration-fast hover:bg-[var(--track-row-bg-hover)] cursor-pointer {player.isJukeboxActive
                ? 'text-[var(--color-teal-400)]'
                : showOutputPopover
                  ? 'text-[var(--accent)]'
                  : 'text-[var(--text-secondary)]'}"
              aria-label="Output target and signal path"
              aria-expanded={showOutputPopover}
              aria-haspopup="dialog"
            >
              <Radio size={15} />
            </button>

            <button
              type="button"
              onclick={() => companion.toggle()}
              class="w-8 h-8 rounded-full flex items-center justify-center transition-colors duration-fast hover:bg-[var(--track-row-bg-hover)] {companion.isOpen
                ? 'text-[var(--accent)]'
                : 'text-[var(--text-secondary)]'}"
              aria-label="Toggle companion panel"
              aria-pressed={companion.isOpen}
            >
              <PanelRight size={16} />
            </button>

            <button
              bind:this={expandBtn}
              onclick={() => expandBtn && onExpand(expandBtn)}
              class="w-8 h-8 rounded-full flex items-center justify-center transition-colors duration-fast text-[var(--text-secondary)] hover:bg-[var(--track-row-bg-hover)] hover:text-[var(--text-primary)]"
              aria-label="Open full player"
            >
              <ChevronUp size={17} />
            </button>

            {#if showOutputPopover}
              <SignalPathPopover
                triggerEl={outputBtn}
                onClose={() => (showOutputPopover = false)}
                className={dockPosition === 'top'
                  ? 'absolute top-full right-0 mt-3'
                  : 'absolute bottom-full right-0 mb-3'}
              />
            {/if}
          </div>
        </div>
      </div>
    {/if}
  </div>
{/if}
