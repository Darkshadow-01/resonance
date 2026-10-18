<script lang="ts">
  import { player, prefersReducedMotion } from '$lib/stores/player.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { getCrossfadeSeconds, getVinylMode, getVinylMotion } from '$lib/services/prefs';
  import { auth } from '$lib/stores/auth.svelte';
  import { formatDuration } from '$lib/utils/format';
  import { applySeekKeys } from '$lib/utils/seek_keys';
  import StarButton from '$lib/components/Common/StarButton.svelte';
  import QueuePanel from './QueuePanel.svelte';
  import VolumeControl from './VolumeControl.svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';
  import { fetchLyrics, type StructuredLyrics } from '$lib/services/lyrics';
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
  } from '@lucide/svelte';

  const SPEEDS = [0.5, 1, 1.5, 2] as const;

  let { onClose, isMobile = false }: { onClose: () => void; isMobile?: boolean } = $props();

  // Ticket 26 → 42 → slice 20 — the record treatment is Full / Simplified /
  // Off (Settings → Playback), and `full` additionally uses one of the three
  // §9.2 speed tokens. Read at mount: the settings route closes the player, so
  // the next open re-reads. Only `full` gets rotation; the reduced-motion
  // check is the second line of defense behind the CSS rule.
  const vinylMode = getVinylMode();
  const vinylMotion = getVinylMotion();
  const reducedMotion = prefersReducedMotion();

  let showQueue = $state(false);
  let showLyrics = $state(false);
  let lyrics = $state<StructuredLyrics | null>(null);
  let lyricsLoading = $state(false);
  let lyricsTrackId = $state<string | null>(null);
  let lyricsDebounce: ReturnType<typeof setTimeout> | null = null;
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
    showLyrics = !showLyrics;
    if (showLyrics) loadLyricsForTrack(player.currentTrack?.id ?? null);
  }

  function loadLyricsForTrack(trackId: string | null) {
    if (lyricsDebounce) clearTimeout(lyricsDebounce);
    if (!trackId) {
      lyrics = null;
      lyricsTrackId = null;
      return;
    }
    if (lyricsTrackId === trackId && lyrics) return;
    lyricsDebounce = setTimeout(async () => {
      lyricsLoading = true;
      lyricsTrackId = trackId;
      lyrics = await fetchLyrics(trackId);
      lyricsLoading = false;
    }, 300);
  }

  // Re-fetch when track changes while lyrics panel open.
  $effect(() => {
    const id = player.currentTrack?.id ?? null;
    if (showLyrics) loadLyricsForTrack(id);
  });

  const coverUrl = $derived(
    player.currentTrack ? getCoverArtUrl(auth, player.currentTrack.cover_art, '600') : null,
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

  /**
   * Ticket 42 — brief §7 asks the destination to show crossfade and preload
   * state rather than leaving both as silent background behaviour.
   *
   * Both prefs are read at mount under the same contract the vinyl toggle
   * uses: the settings route closes the player, so the next open re-reads.
   * `nextWarmed` pairs the `nextTrackWarmed` write-flag with
   * `isNextTrackWarmed()`, which re-checks the live queue so a queue edit
   * cannot leave a stale "prebuffered" claim on screen.
   */
  const crossfadeSeconds = getCrossfadeSeconds();
  const nextWarmed = $derived(player.nextTrackWarmed && player.isNextTrackWarmed());

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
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

  // Swipe-to-dismiss (mobile, ticket 29): a downward drag from the header
  // follows the finger 1:1 and dismisses past the threshold. Handlers live on
  // the dialog root (role="dialog" → no static-element a11y warning) but only
  // engage for drags ORIGINATING in the header — the scrollable body below
  // keeps its native scrolling, and the 8px slop keeps header buttons tappable.
  const SWIPE_SLOP_PX = 8;
  const SWIPE_DISMISS_PX = 96;
  let swipe = $state(0);
  // Sticky once a drag engages: kills the intro slide-up (fill:both would
  // replay it) and parks the sheet at translateY(swipe) until release.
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
      swipeEngaged = true; // kill the intro slide-up for the rest of this mount
      // Capture at the root so the drag survives leaving the header (release
      // lands here even over a button).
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

  onMount(() => {
    // Body scroll lock: the shell root already clips, but mobile Safari
    // rubber-bands a scrollable body underneath the sheet — pin it while the
    // player owns the screen, restore the previous value on unmount.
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

<!-- z-[55]: the player mounts in the ROUTE (earlier in DOM than the layout's
     z-50 mini dock, which would otherwise paint over its transport controls);
     toasts and the command palette both sit at 60 and stay on top. -->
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
  <!-- Ambient backdrop (ADR-0008): a vivid artwork wash plus the two scrims
       that carry text contrast. See `.ambient-*` in app.css for the envelope,
       and the measured reason the scrim — not the glass fill alpha — owns
       legibility over unknown artwork. -->
  <div class="absolute inset-0 overflow-hidden pointer-events-none">
    {#if coverUrl}
      <img src={coverUrl} alt="" class="ambient-wash w-full h-full object-cover scale-125" />
    {/if}
    {#if ambient}
      <!-- Ellipse-bounded so the tint stays in the hero: it must not reach the
           text band, where the scrim's plateau is the contrast guarantee. -->
      <div
        class="absolute inset-0 opacity-35 transition-colors duration-slow"
        style="background: radial-gradient(55% 32% at 50% 26%, {ambient} 0%, transparent 100%);"
      ></div>
    {/if}
    <div class="ambient-scrim-top absolute inset-0"></div>
    <div class="ambient-scrim-bottom absolute inset-0"></div>
  </div>

  <!-- Header — glass (ADR-0008): a frosted bar over the ambient cover wash,
       with a hairline instead of a hard edge. -->
  <div
    bind:this={headerRef}
    class="glass relative flex items-center justify-between px-6 py-4"
    style="border-bottom: var(--border-w) solid var(--glass-border); {isMobile
      ? 'touch-action: none;'
      : ''}"
  >
    {#if isMobile}
      <!-- Drag handle: decorative cue for the swipe-to-dismiss gesture wired
           on the dialog root above (header-originated drags only). -->
      <div
        class="absolute top-2 left-1/2 -translate-x-1/2 w-10 h-1 rounded-full"
        style="background: rgba(255,255,255,0.2);"
        aria-hidden="true"
      ></div>
    {/if}

    <button
      onclick={onClose}
      class="p-2 rounded-full transition-colors duration-fast hover:bg-white/[0.06] touch-44"
      style="color: var(--text-secondary);"
      aria-label="Close player"
    >
      <ChevronDown size={22} />
    </button>

    <p class="eyebrow">Now Playing</p>

    <!-- gap-2 (was gap-1): the two buttons each carry a 44px touch overlay
         that grows 4px past their 36px box, so 4px of gap would have let the
         overlays collide and steal each other's taps. -->
    <div class="flex items-center gap-2">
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
        onclick={() => (showQueue = !showQueue)}
        class="p-2 rounded-full transition-colors duration-fast hover:bg-white/[0.06] touch-44"
        style={showQueue ? 'color: var(--accent);' : 'color: var(--text-secondary);'}
        aria-label={showQueue ? 'Hide queue' : 'Show queue'}
        aria-expanded={showQueue}
      >
        <ListMusic size={20} />
      </button>
    </div>
  </div>

  <!-- Main content -->
  <!-- Main content — `safe center` so a tall stack (long title + 320px art) can
       still scroll to its top instead of clipping the play controls at the
       configured 600px window minimum; art height is also vh-capped. -->
  <div
    class="relative flex-1 flex flex-col items-center min-h-0 overflow-y-auto scrollbar-hide safe-center"
    style={isMobile ? 'padding: 0 1.5rem;' : 'padding: 0 2rem;'}
  >
    {#if player.currentTrack}
      {#if showQueue}
        <!-- The queue *sheet* is on ADR-0008's allow-list; the `/queue` route
             reuses the same component as a page, which is NOT — so the glass
             lives on this wrapper, not inside QueuePanel. -->
        <div class="glass-strong rounded-2xl p-4 w-full max-w-md mx-auto h-full">
          <QueuePanel />
        </div>
      {:else if showLyrics}
        <div
          class="lyrics-scroll w-full max-w-lg mx-auto overflow-y-auto scrollbar-hide animate-fade-in"
          role="region"
          aria-label="Lyrics"
          aria-busy={lyricsLoading}
        >
          {#if lyricsLoading}
            <div class="space-y-3" aria-live="polite">
              {#each Array(8) as _, i (i)}
                <div
                  class="h-4 rounded animate-pulse"
                  style="background: rgba(255,255,255,0.08); width: {70 + ((i * 13) % 30)}%;"
                ></div>
              {/each}
            </div>
          {:else if !lyrics || lyrics.line.length === 0}
            <div
              class="flex flex-col items-center justify-center py-16"
              style="color: var(--text-muted);"
            >
              <Mic2 size={40} class="mb-3 opacity-50" />
              <p class="text-sm">No lyrics available for this track.</p>
            </div>
          {:else}
            <div class="space-y-2 text-center py-4">
              {#each lyrics.line as line, i (i)}
                {#if lyrics.synced}
                  {@const active =
                    line.start != null &&
                    player.currentTime * 1000 >= line.start + (lyrics.offset ?? 0) &&
                    (i === lyrics.line.length - 1 ||
                      (lyrics.line[i + 1]?.start ?? Infinity) + (lyrics.offset ?? 0) >
                        player.currentTime * 1000)}
                  <p
                    class="transition-colors duration-base leading-relaxed"
                    style="color: {active
                      ? 'var(--text-primary); font-weight: 600;'
                      : 'var(--text-tertiary);'}"
                  >
                    {line.value}
                  </p>
                {:else}
                  <p
                    class="transition-colors duration-base leading-relaxed"
                    style="color: var(--text-secondary);"
                  >
                    {line.value}
                  </p>
                {/if}
              {/each}
            </div>
          {/if}
        </div>
      {:else}
        <!-- Album Art -->
        <div
          class="mb-6 shrink-0 animate-scale-in"
          style={isMobile
            ? 'width: min(75vw, 17.5rem, 45vh); height: min(75vw, 17.5rem, 45vh);'
            : 'width: min(20rem, 45vh); height: min(20rem, 45vh);'}
        >
          {#if vinylMode !== 'off'}
            <!-- Ticket 26 → 42 → slice 20 — the record object. `simplified`
                 keeps the composition and drops the motion (the middle of Full
                 / Simplified / Off); rotation also needs the OS to allow it.
                 The speed class is the §9.2 vocabulary: exactly one of
                 spin-slow / spin-fast / wobble, from the stored preference
                 (default `slow`, which is the value that shipped). -->
            <div
              class="vinyl-stage"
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
                <span class="vinyl-label" style={ambient ? `background-color: ${ambient};` : ''}
                ></span>
                <span class="vinyl-hole"></span>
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
          <h2 class="heading heading-2 heading-serif truncate" title={player.currentTrack.title}>
            {player.currentTrack.title}
          </h2>
          <p
            class="truncate mt-1.5 text-base font-medium"
            style="color: var(--text-secondary);"
            title={player.currentTrack.artist}
          >
            {player.currentTrack.artist}
          </p>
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
              // The slider owns its keys: consume them so the page does not
              // scroll instead of seeking (see applySeekKeys).
              if (applySeekKeys(e, (t) => player.seek(t), player.currentTime, player.duration)) {
                e.preventDefault();
              }
            }}
          >
            <div class="relative w-full rounded-full h-1" style="background: var(--range-track);">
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

        <!-- Controls — each control carries a 44px touch overlay; the 2rem/1.5rem
             gaps leave 32/24px between boxes, comfortably more than the two
             halos (11px + 7px) that can meet in the middle. -->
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
            style="color: {player.repeat !== 'off' ? 'var(--accent)' : 'var(--text-secondary)'};"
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
          <!--
            Ticket 57 / slice 20: when the controller cannot change rate (the
            native engine has no time-stretch), there is **no** control here —
            not a disabled chip. A greyed-out 1x in the transport row is dead
            furniture: it reads like a value, occupies the row the real controls
            share, and its `title` is unreachable on touch, where the limitation
            matters most. Pitch-preserving time-stretch is a real DSP slice (a
            dependency, a resampler mode and its own ambience), so the honest
            state until then is absence, documented in ADR-0005 — not varispeed
            dressed up as a feature.
          -->
        </div>

        <!-- Volume (ticket 42) — §7 requires it on the destination, not only
             on the mini dock. Same shared control, same vocabulary; `full`
             scopes its described-by id so it cannot collide with the dock's
             (both mount together in the root layout). -->
        <div class="w-full mt-5" style="max-width: 28rem;">
          <VolumeControl idPrefix="full" className="flex items-center gap-3" />
        </div>

        <!-- Playback-boundary state (ticket 42) — crossfade and the
             next-track prefetch both run silently in the background; §7 asks
             for their state. Mono meta type: this is a readout, not prose. -->
        <div
          class="flex flex-wrap items-center justify-center gap-x-3 gap-y-1 mt-4"
          role="group"
          aria-label="Playback transitions"
        >
          <span class="meta" style="color: var(--text-muted);">
            CROSSFADE {crossfadeSeconds === 0 ? 'OFF' : `${crossfadeSeconds}S`}
          </span>
          <span aria-hidden="true" style="color: var(--text-disabled);">·</span>
          <span class="meta" style="color: {nextWarmed ? 'var(--accent)' : 'var(--text-muted)'};">
            {nextWarmed ? 'NEXT PREBUFFERED' : 'NEXT ON DEMAND'}
          </span>
          {#if player.crossfadeBlocked}
            <span aria-hidden="true" style="color: var(--text-disabled);">·</span>
            <!-- Stated, never silent (ticket 19's rule): the configured
                 crossfade is not happening on this track. -->
            <span class="meta" style="color: var(--warning);">CROSSFADE SKIPPED</span>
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
</div>

<style>
  .lyrics-scroll {
    max-height: min(60vh, 480px);
  }
</style>
