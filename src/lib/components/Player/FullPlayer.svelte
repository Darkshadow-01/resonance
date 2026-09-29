<script lang="ts">
  import { player } from '$lib/stores/player.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import { formatDuration } from '$lib/utils/format';
  import StarButton from '$lib/components/Common/StarButton.svelte';
  import QueuePanel from './QueuePanel.svelte';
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
  let showQueue = $state(false);
  let showLyrics = $state(false);
  let lyrics = $state<StructuredLyrics | null>(null);
  let lyricsLoading = $state(false);
  let lyricsTrackId = $state<string | null>(null);
  let lyricsDebounce: ReturnType<typeof setTimeout> | null = null;
  let isDragging = $state(false);
  let dragTime = $state(0);
  let overlayRef: HTMLElement;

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

  onMount(() => {
    tick().then(() => {
      const closeBtn = overlayRef?.querySelector('button') as HTMLElement | null;
      closeBtn?.focus();
    });
    document.addEventListener('keydown', handleKeydown);
    return () => {
      document.removeEventListener('keydown', handleKeydown);
    };
  });
</script>

<div
  bind:this={overlayRef}
  class="fixed inset-0 z-50 flex flex-col animate-slide-up"
  style="background: var(--bg); padding: env(safe-area-inset-top, 0px) env(safe-area-inset-right, 0px) 0 env(safe-area-inset-left, 0px);"
  role="dialog"
  aria-modal="true"
  aria-label="Full player"
>
  <!-- Background blur + ambient tint from cover color -->
  <div class="absolute inset-0 overflow-hidden pointer-events-none">
    {#if ambient}
      <div
        class="absolute inset-0 opacity-30 transition-colors duration-700"
        style="background: radial-gradient(ellipse at 50% 30%, {ambient} 0%, transparent 70%);"
      ></div>
    {/if}
    {#if coverUrl}
      <img
        src={coverUrl}
        alt=""
        class="w-full h-full object-cover scale-125 blur-[80px] opacity-25"
      />
    {/if}
    <div
      class="absolute inset-0"
      style="background: radial-gradient(ellipse at center, transparent 0%, var(--bg) 75%);"
    ></div>
  </div>

  <!-- Header -->
  <div class="relative flex items-center justify-between px-6 py-4">
    {#if isMobile}
      <!-- Mobile: swipe down handle -->
      <div
        class="absolute top-2 left-1/2 -translate-x-1/2 w-10 h-1 rounded-full"
        style="background: rgba(255,255,255,0.2);"
      ></div>
      <div class="w-10"></div>
    {:else}
      <button
        onclick={onClose}
        class="p-2 rounded-full transition-colors duration-100 hover:bg-white/[0.06] touch-44"
        style="color: var(--text-secondary);"
        aria-label="Close player"
      >
        <ChevronDown size={22} />
      </button>
    {/if}

    <p class="eyebrow">Now Playing</p>

    <!-- gap-2 (was gap-1): the two buttons each carry a 44px touch overlay
         that grows 4px past their 36px box, so 4px of gap would have let the
         overlays collide and steal each other's taps. -->
    <div class="flex items-center gap-2">
      {#if capabilities.supportsLyrics}
        <button
          onclick={toggleLyrics}
          class="p-2 rounded-full transition-colors duration-100 hover:bg-white/[0.06] touch-44"
          style={showLyrics ? 'color: var(--accent);' : 'color: var(--text-secondary);'}
          aria-label={showLyrics ? 'Hide lyrics' : 'Show lyrics'}
          aria-expanded={showLyrics}
        >
          <Mic2 size={20} />
        </button>
      {/if}
      <button
        onclick={() => (showQueue = !showQueue)}
        class="p-2 rounded-full transition-colors duration-100 hover:bg-white/[0.06] touch-44"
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
        <QueuePanel />
      {:else if showLyrics}
        <div
          class="w-full max-w-lg mx-auto overflow-y-auto scrollbar-hide animate-fade-in"
          style="max-height: min(60vh, 480px);"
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
                    class="transition-colors duration-200 leading-relaxed"
                    style="color: {active
                      ? 'var(--text-primary); font-weight: 600;'
                      : 'var(--text-tertiary);'}"
                  >
                    {line.value}
                  </p>
                {:else}
                  <p
                    class="transition-colors duration-200 leading-relaxed"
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
            ? 'width: min(75vw, 280px, 45vh); height: min(75vw, 280px, 45vh);'
            : 'width: min(20rem, 45vh); height: min(20rem, 45vh);'}
        >
          <Artwork
            src={coverUrl}
            alt={player.currentTrack.title}
            fallbackIcon={Music}
            className="w-full h-full rounded-[var(--artwork-radius-hero)] shadow-2xl"
          />
        </div>

        <!-- Track Info -->
        <div class="w-full text-center mb-5 animate-fade-in" style="max-width: 28rem;">
          <h2 class="heading heading-2 heading-serif truncate">{player.currentTrack.title}</h2>
          <p class="truncate mt-1.5 text-base font-medium" style="color: var(--text-secondary);">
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
              if (e.key === 'ArrowRight')
                player.seek(Math.min(player.currentTime + 5, player.duration));
              else if (e.key === 'ArrowLeft') player.seek(Math.max(player.currentTime - 5, 0));
            }}
          >
            <div
              class="relative w-full rounded-full"
              style="background: var(--range-track); height: 4px;"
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
                  class="absolute top-1/2 -translate-y-1/2 w-3.5 h-3.5 rounded-full opacity-0 group-hover:opacity-100 transition-opacity duration-100"
                  style="background: var(--accent); left: calc({progressPercent}% - 7px); box-shadow: 0 0 8px rgba(232,164,58,0.4);"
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
            class="transition-colors duration-100 touch-44"
            style="color: {player.shuffle ? 'var(--accent)' : 'var(--text-secondary)'};"
            aria-label={player.shuffle ? 'Shuffle on' : 'Shuffle off'}
          >
            <Shuffle size={isMobile ? 22 : 20} />
          </button>

          <button
            onclick={() => player.playPrevious()}
            class="transition-colors duration-100 touch-44"
            style="color: var(--text-secondary);"
            aria-label="Previous"
          >
            <SkipBack size={isMobile ? 30 : 26} fill="currentColor" />
          </button>

          <button
            onclick={() => player.togglePlay()}
            class="rounded-full flex items-center justify-center transition-all duration-150 active:scale-95 btn-primary"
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
            class="transition-colors duration-100 touch-44"
            style="color: var(--text-secondary);"
            aria-label="Next"
          >
            <SkipForward size={isMobile ? 30 : 26} fill="currentColor" />
          </button>

          <button
            onclick={() => player.toggleRepeat()}
            class="transition-colors duration-100 touch-44"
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
          {#if player.playbackRate !== 1}
            <button
              onclick={cycleSpeed}
              class="meta font-medium px-2 py-0.5 rounded touch-44"
              style="color: var(--accent); background: var(--accent-muted);"
              aria-label="Playback speed"
            >
              {player.playbackRate}x
            </button>
          {:else}
            <button
              onclick={cycleSpeed}
              class="meta font-medium transition-colors touch-44"
              style="color: var(--text-muted);"
              aria-label="Playback speed"
            >
              {player.playbackRate}x
            </button>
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
