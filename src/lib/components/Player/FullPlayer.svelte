<script lang="ts">
  import { player, prefersReducedMotion } from '$lib/stores/player.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { getVinylMode, getVinylMotion } from '$lib/services/prefs';
  import { auth } from '$lib/stores/auth.svelte';
  import { formatDuration } from '$lib/utils/format';
  import { applySeekKeys } from '$lib/utils/seek_keys';
  import StarButton from '$lib/components/Common/StarButton.svelte';
  import QueuePanel from './QueuePanel.svelte';
  import LyricsView from './LyricsView.svelte';
  import VolumeControl from './VolumeControl.svelte';
  import AcousticComfortPopover from './AcousticComfortPopover.svelte';
  import SleepTimerPopover from './SleepTimerPopover.svelte';
  import SignalPathPopover from './SignalPathPopover.svelte';
  import { formatSignalLine, parseTrackAudioFormat } from '$lib/services/audioQuality';
  import Artwork from '$lib/components/Common/Artwork.svelte';
  import { acoustic } from '$lib/stores/acoustic.svelte';
  import { sleepTimer } from '$lib/stores/sleepTimer.svelte';
  import { capabilities } from '$lib/stores/capabilities.svelte';
  import { extractAmbientColor } from '$lib/utils/ambient_color';
  import { onMount, tick } from 'svelte';
  import {
    Play,
    Pause,
    SkipBack,
    SkipForward,
    ChevronDown,
    Repeat,
    Repeat1,
    Shuffle,
    Music,
    ListMusic,
    Mic2,
    SlidersHorizontal,
    Moon,
    Radio,
  } from '@lucide/svelte';

  const SPEEDS = [0.5, 1, 1.5, 2] as const;

  let { onClose, isMobile = false }: { onClose: () => void; isMobile?: boolean } = $props();

  const vinylMode = getVinylMode();
  const vinylMotion = getVinylMotion();
  const reducedMotion = prefersReducedMotion();

  let showQueue = $state(false);
  let showLyrics = $state(false);
  let desktopTab = $state<'lyrics' | 'queue'>('lyrics');
  let showAcoustic = $state(false);
  let showSleep = $state(false);
  let showSignalPath = $state(false);
  let acousticBtn: HTMLElement | null = $state(null);
  let sleepBtn: HTMLElement | null = $state(null);
  let signalBtn: HTMLElement | null = $state(null);

  let isDragging = $state(false);
  let dragTime = $state(0);
  let overlayRef: HTMLElement;
  let headerRef: HTMLElement;

  function cycleSpeed() {
    const idx = SPEEDS.indexOf(player.playbackRate as (typeof SPEEDS)[number]);
    const next = SPEEDS[(idx + 1) % SPEEDS.length]!;
    player.setPlaybackRate(next);
  }

  function toggleLyrics() {
    if (!isMobile) {
      desktopTab = 'lyrics';
      return;
    }
    showQueue = false;
    showLyrics = !showLyrics;
  }

  function toggleQueue() {
    if (!isMobile) {
      desktopTab = 'queue';
      return;
    }
    showLyrics = false;
    showQueue = !showQueue;
  }

  const coverUrl = $derived(
    player.currentTrack ? getCoverArtUrl(auth, player.currentTrack.cover_art, '600') : null,
  );
  const trackMeta = $derived(player.getTrackMeta?.(player.currentTrack?.id) ?? null);
  const trackFormat = $derived(player.liveTrackFormat ?? parseTrackAudioFormat(trackMeta));
  const signalLine = $derived(
    formatSignalLine(trackFormat, {
      kind: player.controllerKind,
      outputRate: acoustic.deviceInfo?.sampleRate ?? null,
    }),
  );

  let ambient = $state<string | null>(null);

  $effect(() => {
    const src = coverUrl;
    if (!src) {
      ambient = null;
      return;
    }
    let cancelled = false;
    void extractAmbientColor(src).then((c) => {
      if (!cancelled) ambient = c;
    });
    return () => {
      cancelled = true;
    };
  });

  const displayTime = $derived(isDragging ? dragTime : player.currentTime);

  const progressPercent = $derived.by(() => {
    if (!player.duration) return 0;
    const pct = (displayTime / player.duration) * 100;
    return Number.isFinite(pct) ? pct : 0;
  });

  const bufferedPercents = $derived.by(() => {
    if (!player.duration || player.buffered.length === 0) return [];
    return player.buffered.map((range) => ({
      start: (range.start / player.duration) * 100,
      end: (range.end / player.duration) * 100,
    }));
  });

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      if (showAcoustic || showSleep || showSignalPath) return;
      e.preventDefault();
      onClose();
    }
    if (e.key === 'Tab') {
      const focusable = overlayRef?.querySelectorAll(
        'button, [href], input, select, textarea, [tabindex]:not([tabindex="-1"])',
      );
      if (!focusable || focusable.length === 0) return;
      const first = focusable[0] as HTMLElement;
      const last = focusable[focusable.length - 1] as HTMLElement;
      if (e.shiftKey && document.activeElement === first) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault();
        first.focus();
      }
    }
  }

  const SWIPE_SLOP_PX = 8;
  const SWIPE_DISMISS_PX = 96;
  let swipe = $state(0);
  let swipeEngaged = $state(false);
  let swipePointerId: number | null = null;
  let swipeTracking = false;
  let swipeStartY = 0;

  function sheetPointerDown(e: PointerEvent): void {
    if (!isMobile) return;
    if (!headerRef?.contains(e.target as Node)) return;
    swipePointerId = e.pointerId;
    swipeStartY = e.clientY;
    swipeTracking = false;
  }

  function sheetPointerMove(e: PointerEvent): void {
    if (e.pointerId !== swipePointerId) return;
    const dy = e.clientY - swipeStartY;
    if (!swipeTracking) {
      if (dy < SWIPE_SLOP_PX) return;
      swipeTracking = true;
      swipeEngaged = true;
      overlayRef?.setPointerCapture?.(e.pointerId);
    }
    swipe = Math.max(dy, 0);
  }

  function sheetPointerUp(e: PointerEvent): void {
    if (e.pointerId !== swipePointerId) return;
    const dismiss = swipeTracking && swipe >= SWIPE_DISMISS_PX;
    resetSwipe();
    if (dismiss) onClose();
  }

  function sheetPointerCancel(e: PointerEvent): void {
    if (e.pointerId !== swipePointerId) return;
    resetSwipe();
  }

  function resetSwipe(): void {
    swipePointerId = null;
    swipeTracking = false;
    swipe = 0;
  }

  const ART_SWIPE_SLOP_PX = 16;
  const ART_SWIPE_TRIGGER_PX = 64;
  let artStageRef: HTMLElement | null = $state(null);
  let artPointerId: number | null = null;
  let artStartX = 0;
  let artStartY = 0;
  let artLastDeltaX = 0;
  let artSwiping = $state(false);
  let artDeltaVw = $state(0);

  function artPointerDown(e: PointerEvent): void {
    if (!isMobile || artPointerId !== null) return;
    artPointerId = e.pointerId;
    artStartX = e.clientX;
    artStartY = e.clientY;
    artLastDeltaX = 0;
    artSwiping = false;
    artDeltaVw = 0;
  }

  function artPointerMove(e: PointerEvent): void {
    if (!isMobile || e.pointerId !== artPointerId) return;
    const dx = e.clientX - artStartX;
    const dy = e.clientY - artStartY;
    if (!artSwiping) {
      if (Math.abs(dx) > ART_SWIPE_SLOP_PX && Math.abs(dx) > Math.abs(dy) * 1.35) {
        artSwiping = true;
        artStageRef?.setPointerCapture?.(e.pointerId);
      } else {
        return;
      }
    }
    artLastDeltaX = dx;
    const width = typeof window !== 'undefined' && window.innerWidth > 0 ? window.innerWidth : 390;
    artDeltaVw = Math.max(-14, Math.min(14, (dx / width) * 100));
  }

  function resetArtSwipe(): void {
    artPointerId = null;
    artLastDeltaX = 0;
    artSwiping = false;
    artDeltaVw = 0;
  }

  function artPointerUp(e: PointerEvent): void {
    if (e.pointerId !== artPointerId) return;
    const dx = artLastDeltaX;
    const wasSwiping = artSwiping;
    resetArtSwipe();
    if (!wasSwiping) return;
    if (dx <= -ART_SWIPE_TRIGGER_PX) {
      player.playNext();
    } else if (dx >= ART_SWIPE_TRIGGER_PX) {
      player.playPrevious();
    }
  }

  function artPointerCancel(e: PointerEvent): void {
    if (e.pointerId !== artPointerId) return;
    resetArtSwipe();
  }

  onMount(() => {
    void acoustic.load();
    const prevBodyOverflow = document.body.style.overflow;
    document.body.style.overflow = 'hidden';
    tick().then(() => {
      const closeBtn = overlayRef?.querySelector('button') as HTMLElement | null;
      closeBtn?.focus();
    });
    document.addEventListener('keydown', handleKeydown);
    return () => {
      document.body.style.overflow = prevBodyOverflow;
      document.removeEventListener('keydown', handleKeydown);
    };
  });
</script>

<div
  bind:this={overlayRef}
  class="fixed inset-0 z-[55] flex flex-col animate-slide-up"
  style="background: var(--bg); padding: env(safe-area-inset-top, 0) env(safe-area-inset-right, 0) 0 env(safe-area-inset-left, 0); {swipeEngaged
    ? `animation: none; transform: translateY(${swipe}px);`
    : ''}"
  role="dialog"
  aria-modal="true"
  aria-label="Full player"
  tabindex="-1"
  onpointerdown={sheetPointerDown}
  onpointermove={sheetPointerMove}
  onpointerup={sheetPointerUp}
  onpointercancel={sheetPointerCancel}
>
  <!-- Ambient backdrop (ADR-0008) -->
  <div class="absolute inset-0 overflow-hidden pointer-events-none">
    {#if coverUrl}
      <img src={coverUrl} alt="" class="ambient-wash w-full h-full object-cover scale-125" />
    {/if}
    {#if ambient}
      <div
        class="absolute inset-0 opacity-35 transition-colors duration-slow"
        style="background: radial-gradient(55% 32% at 50% 26%, {ambient} 0%, transparent 100%);"
      ></div>
    {/if}
    <div class="ambient-scrim-top absolute inset-0"></div>
    <div class="ambient-scrim-bottom absolute inset-0"></div>
  </div>

  <!-- Header — glass (ADR-0008) -->
  <div
    bind:this={headerRef}
    class="glass relative z-30 flex items-center justify-between {isMobile
      ? 'px-4 pt-5 pb-3'
      : 'px-6 py-4'}"
    style="border-bottom: var(--border-w) solid var(--glass-border); {isMobile
      ? 'touch-action: none;'
      : ''}"
  >
    {#if isMobile}
      <div
        class="absolute top-2 left-1/2 -translate-x-1/2 w-10 h-1 rounded-full"
        style="background: rgba(255,255,255,0.28);"
        aria-hidden="true"
      ></div>
    {/if}

    <button
      onclick={onClose}
      class="{isMobile
        ? 'glass-liquid-circle w-11 h-11 flex items-center justify-center text-[var(--text-primary)]'
        : 'p-2'} rounded-full transition-colors duration-fast hover:bg-white/[0.08] touch-44"
      style={isMobile ? undefined : 'color: var(--text-secondary);'}
      aria-label="Close player"
    >
      <ChevronDown size={22} />
    </button>

    <p class="eyebrow">Now Playing</p>

    <div class="flex items-center gap-1.5">
      <div class="relative">
        <button
          bind:this={acousticBtn}
          type="button"
          onclick={() => {
            showSleep = false;
            showSignalPath = false;
            showAcoustic = !showAcoustic;
          }}
          class="p-2 rounded-full transition-colors duration-fast hover:bg-white/[0.06] {isMobile
            ? 'touch-44'
            : ''}"
          style={showAcoustic || acoustic.isNonFlat
            ? 'color: var(--accent);'
            : 'color: var(--text-secondary);'}
          aria-label="Acoustic Comfort"
          aria-expanded={showAcoustic}
          aria-haspopup="dialog"
        >
          <SlidersHorizontal size={18} />
        </button>
        {#if showAcoustic}
          <AcousticComfortPopover
            triggerEl={acousticBtn}
            onClose={() => (showAcoustic = false)}
            className={isMobile ? 'fixed top-16 right-4' : 'absolute top-full right-0 mt-2'}
          />
        {/if}
      </div>

      <div class="relative">
        <button
          bind:this={sleepBtn}
          type="button"
          onclick={() => {
            showAcoustic = false;
            showSignalPath = false;
            showSleep = !showSleep;
          }}
          class="inline-flex items-center gap-1.5 px-2 py-1.5 rounded-full transition-colors duration-fast hover:bg-white/[0.06] {isMobile
            ? 'touch-44'
            : ''}"
          style={showSleep || sleepTimer.active
            ? 'color: var(--accent);'
            : 'color: var(--text-secondary);'}
          aria-label="Sleep Timer"
          aria-expanded={showSleep}
          aria-haspopup="dialog"
        >
          <Moon size={18} />
          {#if sleepTimer.active}
            <span class="meta tabular-nums" style="color: var(--accent);">
              {sleepTimer.formattedRemaining}
            </span>
          {/if}
        </button>
        {#if showSleep}
          <SleepTimerPopover
            triggerEl={sleepBtn}
            onClose={() => (showSleep = false)}
            className={isMobile ? 'fixed top-16 right-4' : 'absolute top-full right-0 mt-2'}
          />
        {/if}
      </div>

      {#if isMobile}
        {#if capabilities.supportsLyrics}
          <button
            onclick={toggleLyrics}
            class="p-2 rounded-full transition-colors duration-fast hover:bg-white/[0.06] touch-44"
            style={showLyrics ? 'color: var(--accent);' : 'color: var(--text-secondary);'}
            aria-label={showLyrics ? 'Hide lyrics' : 'Show lyrics'}
            aria-expanded={showLyrics}
          >
            <Mic2 size={20} />
          </button>
        {/if}
        <button
          onclick={toggleQueue}
          class="p-2 rounded-full transition-colors duration-fast hover:bg-white/[0.06] touch-44"
          style={showQueue ? 'color: var(--accent);' : 'color: var(--text-secondary);'}
          aria-label={showQueue ? 'Hide queue' : 'Show queue'}
          aria-expanded={showQueue}
        >
          <ListMusic size={20} />
        </button>
      {/if}
    </div>
  </div>

  <!-- Main content -->
  <div
    class="relative flex-1 flex flex-col items-center min-h-0 overflow-y-auto scrollbar-hide safe-center"
    style={isMobile ? 'padding: 0 1.5rem;' : 'padding: 0 2rem;'}
  >
    {#if player.currentTrack}
      {#if isMobile && showQueue}
        <div class="glass-strong rounded-2xl p-4 w-full max-w-md mx-auto h-full my-3">
          <QueuePanel />
        </div>
      {:else if isMobile && showLyrics}
        <div class="w-full max-w-lg mx-auto h-full flex flex-col pt-3 pb-4 min-h-0">
          <!-- Apple Music Sing compact top track bar -->
          <div
            class="flex items-center justify-between gap-3 pb-3 mb-2 border-b border-[var(--border-subtle)] shrink-0"
          >
            <div class="flex items-center gap-3 min-w-0 flex-1">
              <Artwork
                src={coverUrl}
                alt={player.currentTrack.title}
                fallbackIcon={Music}
                fadeIn={false}
                className="w-11 h-11 rounded-lg shrink-0 shadow-md"
              />
              <div class="min-w-0">
                <p
                  class="text-sm font-semibold truncate text-[var(--text-primary)]"
                  title={player.currentTrack.title}
                >
                  {player.currentTrack.title}
                </p>
                <p
                  class="text-xs truncate text-[var(--text-secondary)]"
                  title={player.currentTrack.artist}
                >
                  {player.currentTrack.artist}
                </p>
              </div>
            </div>
            <div class="flex items-center gap-2 shrink-0">
              <div
                class="glass-liquid-circle w-10 h-10 rounded-full flex items-center justify-center"
              >
                <StarButton
                  id={player.currentTrack.id}
                  type="track"
                  starred={!!player.currentTrack.starred}
                />
              </div>
            </div>
          </div>

          <div class="flex-1 min-h-0 overflow-hidden">
            <LyricsView track={player.currentTrack} immersive={true} />
          </div>

          <!-- Compact bottom transport inside Lyrics Sing view -->
          <div
            class="pt-3 mt-2 border-t border-[var(--border-subtle)] flex items-center justify-center gap-6 shrink-0"
          >
            <button
              type="button"
              onclick={() => player.playPrevious()}
              class="w-11 h-11 rounded-full flex items-center justify-center text-[var(--text-primary)] hover:bg-white/10 active:scale-90 transition-transform duration-fast"
              aria-label="Previous track"
            >
              <SkipBack size={24} fill="currentColor" />
            </button>
            <button
              type="button"
              onclick={() => player.togglePlay()}
              class="w-14 h-14 rounded-full flex items-center justify-center active:scale-95 btn btn-primary"
              aria-label={player.isPlaying ? 'Pause' : 'Play'}
            >
              {#if player.isPlaying}
                <Pause size={24} fill="currentColor" />
              {:else}
                <Play size={24} fill="currentColor" class="ml-0.5" />
              {/if}
            </button>
            <button
              type="button"
              onclick={() => player.playNext()}
              class="w-11 h-11 rounded-full flex items-center justify-center text-[var(--text-primary)] hover:bg-white/10 active:scale-90 transition-transform duration-fast"
              aria-label="Next track"
            >
              <SkipForward size={24} fill="currentColor" />
            </button>
          </div>
        </div>
      {:else}
        <div
          class={isMobile
            ? 'w-full flex flex-col items-center'
            : 'w-full max-w-6xl mx-auto grid grid-cols-1 md:grid-cols-[1fr_minmax(22rem,28rem)] gap-8 items-center py-6'}
        >
          <!-- Primary Sanctuary Column: Vinyl / Artwork + Title + Seek + Transport + Volume -->
          <div class="w-full flex flex-col items-center">
            <div
              bind:this={artStageRef}
              onpointerdown={artPointerDown}
              onpointermove={artPointerMove}
              onpointerup={artPointerUp}
              onpointercancel={artPointerCancel}
              role="presentation"
              class="mb-6 shrink-0 animate-scale-in"
              style={isMobile
                ? `width: min(72vw, 17rem, 42vh); height: min(72vw, 17rem, 42vh); touch-action: pan-y;${artSwiping && !reducedMotion ? ` transform: translateX(${artDeltaVw}vw);` : ''}`
                : 'width: min(20rem, 45vh); height: min(20rem, 45vh);'}
            >
              {#if vinylMode !== 'off'}
                <div
                  class="vinyl-stage vinyl-stage-player"
                  class:vinyl-spinning={vinylMode === 'full' && player.isPlaying && !reducedMotion}
                >
                  <div class="vinyl-sleeve">
                    <Artwork
                      src={coverUrl}
                      alt={player.currentTrack.title}
                      fallbackIcon={Music}
                      className="w-full h-full rounded-[var(--artwork-radius-hero)] shadow-2xl"
                    />
                  </div>
                  <div
                    class="vinyl-disc"
                    class:vinyl-spin-slow={vinylMotion === 'slow'}
                    class:vinyl-spin-fast={vinylMotion === 'fast'}
                    class:vinyl-wobble={vinylMotion === 'wobble'}
                    aria-hidden="true"
                  >
                    <span
                      class="vinyl-label"
                      data-title={player.currentTrack.title}
                      data-artist={player.currentTrack.artist}
                      style={ambient ? `background-color: ${ambient};` : ''}
                    ></span>
                    <span class="vinyl-hole"></span>
                  </div>
                  <div class="vinyl-tonearm" aria-hidden="true">
                    <span class="vinyl-tonearm-pivot"></span>
                    <span class="vinyl-tonearm-shaft"></span>
                    <span class="vinyl-tonearm-head"></span>
                  </div>
                </div>
              {:else}
                <Artwork
                  src={coverUrl}
                  alt={player.currentTrack.title}
                  fallbackIcon={Music}
                  className="w-full h-full rounded-[var(--artwork-radius-hero)] shadow-2xl"
                />
              {/if}
            </div>

            <!-- Track Info -->
            <div class="w-full text-center mb-5 animate-fade-in" style="max-width: 28rem;">
              <h2
                class="heading heading-2 heading-serif truncate"
                title={player.currentTrack.title}
              >
                {player.currentTrack.title}
              </h2>
              <p
                class="truncate mt-1.5 text-base font-medium"
                style="color: var(--text-secondary);"
                title={player.currentTrack.artist}
              >
                {#if trackMeta?.artist_id}
                  <a
                    href="/artist/{trackMeta.artist_id}"
                    onclick={onClose}
                    class="hover:text-[var(--text-primary)] hover:underline transition-colors"
                  >
                    {player.currentTrack.artist}
                  </a>
                {:else}
                  {player.currentTrack.artist}
                {/if}
                {#if trackMeta?.album && trackMeta?.album_id}
                  <span aria-hidden="true"> · </span>
                  <a
                    href="/album/{trackMeta.album_id}"
                    onclick={onClose}
                    class="hover:text-[var(--text-primary)] hover:underline transition-colors text-[var(--text-tertiary)]"
                  >
                    {trackMeta.album}
                  </a>
                {/if}
              </p>

              <!-- Signal Path trigger (unboxed readout; never a stacked pill shelf) -->
              <div class="relative flex w-full max-w-full justify-center mt-2 px-2">
                <button
                  bind:this={signalBtn}
                  type="button"
                  onclick={() => {
                    showAcoustic = false;
                    showSleep = false;
                    showSignalPath = !showSignalPath;
                  }}
                  aria-label={`Audio signal path: ${
                    player.isJukeboxActive
                      ? 'Jukebox · Server'
                      : `${signalLine || 'Signal Path'}${player.currentIsLocal ? ' · Offline' : ''}`
                  } — inspect details`}
                  aria-expanded={showSignalPath}
                  aria-haspopup="dialog"
                  class="inline-flex items-center justify-center gap-1.5 px-2.5 py-1 max-w-full rounded-md meta transition-colors duration-fast hover:bg-white/[0.06] cursor-pointer {isMobile
                    ? 'min-h-11 min-w-11'
                    : ''}"
                  style={player.isJukeboxActive
                    ? 'color: var(--color-teal-400);'
                    : showSignalPath || trackFormat.isLossless
                      ? 'color: var(--accent);'
                      : 'color: var(--text-tertiary);'}
                >
                  <Radio size={12} aria-hidden="true" />
                  <span class="truncate" title={trackFormat.detailLabel}>
                    {player.isJukeboxActive
                      ? 'Jukebox · Server'
                      : `${signalLine || 'Signal Path'}${player.currentIsLocal ? ' · Offline' : ''}`}
                  </span>
                </button>
              </div>
            </div>

            <!-- Seek Bar -->
            <div class="w-full mb-5" style="max-width: 28rem;">
              <div
                class="w-full py-2 -my-2 cursor-pointer group"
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
                  if (
                    applySeekKeys(e, (t) => player.seek(t), player.currentTime, player.duration)
                  ) {
                    e.preventDefault();
                  }
                }}
              >
                <div
                  class="relative w-full rounded-full h-1"
                  style="background: var(--range-track);"
                >
                  {#each bufferedPercents as range (range.start)}
                    <div
                      class="absolute top-0 h-full rounded-full"
                      style="background: rgba(255,255,255,0.15); left: {range.start}%; width: {range.end -
                        range.start}%;"
                    ></div>
                  {/each}
                  <div
                    class="absolute left-0 top-0 h-full rounded-full transition-none"
                    style="background: var(--accent); width: {progressPercent}%;"
                  ></div>
                  {#if !isMobile}
                    <div
                      class="absolute top-1/2 -translate-x-1/2 -translate-y-1/2 w-3.5 h-3.5 rounded-full opacity-0 group-hover:opacity-100 transition-opacity duration-fast"
                      style="background: var(--accent); left: {progressPercent}%; box-shadow: var(--range-thumb-glow);"
                    ></div>
                  {/if}
                </div>
              </div>
              <div class="flex justify-between mt-2">
                <span class="meta" style="color: var(--text-muted);">
                  {formatDuration(displayTime)}
                </span>
                <span class="meta" style="color: var(--text-muted);">
                  -{formatDuration(player.duration - displayTime)}
                </span>
              </div>
            </div>

            <!-- Controls -->
            <div class="flex items-center" style="gap: {isMobile ? '2rem;' : '1.5rem;'}">
              <button
                onclick={() => player.toggleShuffle()}
                class="transition-colors duration-fast touch-44"
                style="color: {player.shuffle ? 'var(--accent)' : 'var(--text-secondary)'};"
                aria-label={player.shuffle ? 'Shuffle on' : 'Shuffle off'}
              >
                <Shuffle size={isMobile ? 22 : 20} />
              </button>

              <button
                onclick={() => player.playPrevious()}
                class="transition-colors duration-fast touch-44"
                style="color: var(--text-secondary);"
                aria-label="Previous"
              >
                <SkipBack size={isMobile ? 30 : 26} fill="currentColor" />
              </button>

              <button
                onclick={() => player.togglePlay()}
                class="rounded-full flex items-center justify-center active:scale-95 btn btn-primary"
                style={isMobile ? 'width: 4.25rem; height: 4.25rem;' : 'width: 4rem; height: 4rem;'}
                aria-label={player.isPlaying ? 'Pause' : 'Play'}
              >
                {#if player.isPlaying}
                  <Pause size={isMobile ? 30 : 28} fill="currentColor" />
                {:else}
                  <Play size={isMobile ? 30 : 28} fill="currentColor" class="ml-1" />
                {/if}
              </button>

              <button
                onclick={() => player.playNext()}
                class="transition-colors duration-fast touch-44"
                style="color: var(--text-secondary);"
                aria-label="Next"
              >
                <SkipForward size={isMobile ? 30 : 26} fill="currentColor" />
              </button>

              <button
                onclick={() => player.toggleRepeat()}
                class="transition-colors duration-fast touch-44"
                style="color: {player.repeat !== 'off'
                  ? 'var(--accent)'
                  : 'var(--text-secondary)'};"
                aria-label={player.repeat === 'one'
                  ? 'Repeat one'
                  : player.repeat === 'all'
                    ? 'Repeat all'
                    : 'Repeat off'}
              >
                {#if player.repeat === 'one'}
                  <Repeat1 size={isMobile ? 22 : 20} />
                {:else}
                  <Repeat size={isMobile ? 22 : 20} />
                {/if}
              </button>
            </div>

            <!-- Star + Speed -->
            <div class="flex items-center gap-6 mt-5">
              <StarButton
                id={player.currentTrack.id}
                type="track"
                starred={!!player.currentTrack.starred}
              />
              {#if player.supportsPlaybackRate}
                {#if player.playbackRate !== 1}
                  <button
                    onclick={cycleSpeed}
                    class="meta font-medium px-2 py-0.5 rounded touch-44"
                    style="color: var(--accent); background: var(--accent-muted);"
                    aria-label={`Playback speed ${player.playbackRate}x`}
                  >
                    {player.playbackRate}x
                  </button>
                {:else}
                  <button
                    onclick={cycleSpeed}
                    class="meta font-medium transition-colors touch-44"
                    style="color: var(--text-muted);"
                    aria-label={`Playback speed ${player.playbackRate}x`}
                  >
                    {player.playbackRate}x
                  </button>
                {/if}
              {/if}
            </div>

            <!-- Volume -->
            <div class="w-full mt-5" style="max-width: 28rem;">
              <VolumeControl idPrefix="full" className="flex items-center gap-3" />
            </div>
          </div>

          <!-- Desktop Right Column: Two-Column Stillness Mode Companion -->
          {#if !isMobile}
            <section
              aria-label="Stillness companion"
              class="flex flex-col rounded-2xl p-4 h-[min(32rem,68vh)] min-h-0 bg-[var(--color-surface-1)] border border-[var(--border)]"
            >
              <div
                class="flex items-center gap-2 pb-3 mb-3 border-b border-[var(--border-subtle)]"
                role="tablist"
                aria-label="Stillness companion tabs"
              >
                <button
                  type="button"
                  role="tab"
                  aria-selected={desktopTab === 'lyrics'}
                  onclick={() => (desktopTab = 'lyrics')}
                  class="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-full text-xs font-medium transition-colors duration-fast cursor-pointer {desktopTab ===
                  'lyrics'
                    ? 'bg-[var(--accent-tint)] text-[var(--accent)] border border-[var(--accent-tint-border)]'
                    : 'text-[var(--text-secondary)]'}"
                >
                  <Mic2 size={14} />
                  Lyrics
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={desktopTab === 'queue'}
                  onclick={() => (desktopTab = 'queue')}
                  class="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-full text-xs font-medium transition-colors duration-fast cursor-pointer {desktopTab ===
                  'queue'
                    ? 'bg-[var(--accent-tint)] text-[var(--accent)] border border-[var(--accent-tint-border)]'
                    : 'text-[var(--text-secondary)]'}"
                >
                  <ListMusic size={14} />
                  Up Next
                </button>
              </div>

              <div class="flex-1 min-h-0 overflow-hidden">
                {#if desktopTab === 'lyrics'}
                  <LyricsView track={player.currentTrack} compact={true} />
                {:else}
                  <QueuePanel />
                {/if}
              </div>
            </section>
          {/if}
        </div>
      {/if}
    {:else}
      <div class="flex flex-col items-center" style="color: var(--text-muted);">
        <Music size={48} class="mb-4" />
        <p>No track playing</p>
      </div>
    {/if}
  </div>

  {#if showSignalPath}
    <div class="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/55">
      <SignalPathPopover
        triggerEl={signalBtn}
        onClose={() => (showSignalPath = false)}
        onNavigate={onClose}
      />
    </div>
  {/if}
</div>
