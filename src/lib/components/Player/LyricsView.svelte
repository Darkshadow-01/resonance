<script lang="ts">
  import { onDestroy } from 'svelte';
  import { Mic2, RotateCcw, Minus, Plus } from '@lucide/svelte';
  import { player } from '$lib/stores/player.svelte';
  import { fetchLyrics, type StructuredLyrics } from '$lib/services/lyrics';
  import { getTrackLyricsOffsetMs, setTrackLyricsOffsetMs } from '$lib/services/prefs';
  import { capabilities } from '$lib/stores/capabilities.svelte';
  import { classifyLyricLineFocus } from '$lib/utils/mobile_liquid_glass';

  export interface LyricsTrackInput {
    id: string;
    title?: string | null;
    artist?: string | null;
    album?: string | null;
    duration?: number | null;
  }

  let {
    track = null,
    compact = false,
    immersive = false,
  }: {
    track?: LyricsTrackInput | null;
    compact?: boolean;
    immersive?: boolean;
  } = $props();

  let lyrics = $state<StructuredLyrics | null>(null);
  let loading = $state(false);
  let loadedTrackId = $state<string | null>(null);
  let scrollContainer: HTMLElement | undefined = $state();
  let manualScrollLock = $state(false);
  let userOffsetMs = $state(0);
  let lockTimeout: ReturnType<typeof setTimeout> | null = null;
  let fetchSeq = 0;

  $effect(() => {
    const id = track?.id ?? null;
    if (!id) {
      lyrics = null;
      loadedTrackId = null;
      loading = false;
      userOffsetMs = 0;
      return;
    }
    if (loadedTrackId === id) return;

    userOffsetMs = getTrackLyricsOffsetMs(id);
    const seq = ++fetchSeq;
    const title = track?.title ?? undefined;
    const artist = track?.artist ?? undefined;
    const album = track?.album ?? undefined;
    const duration = track?.duration ?? undefined;
    const timer = setTimeout(async () => {
      loading = true;
      try {
        const result = await fetchLyrics(id, { title, artist, album, duration });
        if (seq !== fetchSeq) return;
        lyrics = result;
        loadedTrackId = id;
      } finally {
        if (seq === fetchSeq) loading = false;
      }
    }, 150);

    return () => clearTimeout(timer);
  });

  const effectiveTimeMs = $derived(player.currentTime * 1000 + userOffsetMs);

  const activeLineIndex = $derived.by(() => {
    if (!lyrics?.synced || !lyrics.line.length) return -1;
    const offset = lyrics.offset ?? 0;
    const nowMs = effectiveTimeMs;
    let active = -1;
    for (let i = 0; i < lyrics.line.length; i++) {
      const start = lyrics.line[i]?.start;
      if (start != null && nowMs >= start + offset) {
        active = i;
      }
    }
    return active;
  });

  $effect(() => {
    const idx = activeLineIndex;
    if (idx < 0 || manualScrollLock || !scrollContainer) return;
    const el = scrollContainer.querySelector(`[data-lyric-index="${idx}"]`) as HTMLElement | null;
    if (el && typeof el.scrollIntoView === 'function') {
      el.scrollIntoView({ block: 'center', behavior: 'smooth' });
    }
  });

  function engageManualScrollLock() {
    manualScrollLock = true;
    if (lockTimeout) clearTimeout(lockTimeout);
    lockTimeout = setTimeout(() => {
      manualScrollLock = false;
    }, 4500);
  }

  function resyncScroll() {
    manualScrollLock = false;
    if (lockTimeout) {
      clearTimeout(lockTimeout);
      lockTimeout = null;
    }
    if (activeLineIndex >= 0 && scrollContainer) {
      const el = scrollContainer.querySelector(
        `[data-lyric-index="${activeLineIndex}"]`,
      ) as HTMLElement | null;
      if (el && typeof el.scrollIntoView === 'function') {
        el.scrollIntoView({ block: 'center', behavior: 'smooth' });
      }
    }
  }

  function seekToLine(startMs: number | null) {
    if (startMs == null) return;
    const offset = lyrics?.offset ?? 0;
    const seconds = Math.max(0, (startMs + offset - userOffsetMs) / 1000);
    player.seek(seconds);
    resyncScroll();
  }

  function nudgeOffset(deltaMs: number) {
    if (!track?.id) return;
    const next = Math.max(-5000, Math.min(5000, userOffsetMs + deltaMs));
    userOffsetMs = next;
    setTrackLyricsOffsetMs(track.id, next);
  }

  function resetOffset() {
    if (!track?.id) return;
    userOffsetMs = 0;
    setTrackLyricsOffsetMs(track.id, 0);
  }

  function formatOffsetSec(ms: number): string {
    const s = ms / 1000;
    if (s === 0) return '0.00s';
    return `${s > 0 ? '+' : ''}${s.toFixed(2)}s`;
  }

  function activeWordIdxForLine(
    words: Array<{ start: number; text: string }> | undefined,
    isActiveLine: boolean,
  ): number {
    if (!isActiveLine || !words?.length) return -1;
    const offset = lyrics?.offset ?? 0;
    const nowMs = effectiveTimeMs;
    let active = -1;
    for (let j = 0; j < words.length; j++) {
      if (nowMs >= words[j]!.start + offset) active = j;
    }
    return active;
  }

  const provenanceLabel = $derived.by(() => {
    if (!lyrics?.source) return null;
    if (lyrics.source === 'lrclib') return 'LRCLIB';
    if (lyrics.source === 'cache') return 'Cached';
    return 'Server';
  });

  onDestroy(() => {
    if (lockTimeout) clearTimeout(lockTimeout);
  });
</script>

<div
  class="relative flex flex-col min-h-0 h-full w-full"
  role="region"
  aria-label="Lyrics"
  aria-busy={loading}
  onpointerdown={engageManualScrollLock}
  ontouchstart={engageManualScrollLock}
>
  {#if provenanceLabel && lyrics && lyrics.line.length > 0}
    <div
      class="flex flex-wrap items-center justify-between gap-2 pb-2 mb-1 border-b border-[var(--border-subtle)]"
    >
      <span class="meta text-[var(--text-muted)]">
        {lyrics.synced ? 'Synced' : 'Plain text'} · {provenanceLabel}
      </span>
      <div class="flex items-center gap-1.5">
        {#if lyrics.synced}
          <div
            class="inline-flex items-center gap-0.5 rounded-full bg-[var(--color-surface-2)] border border-[var(--border)] px-1 py-0.5"
          >
            <button
              type="button"
              onclick={() => nudgeOffset(-250)}
              class="p-1 rounded-full text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              aria-label="Delay lyrics by 0.25s"
              title="Delay lyrics (-0.25s)"
            >
              <Minus size={11} />
            </button>
            <button
              type="button"
              onclick={resetOffset}
              class="meta px-1.5 tabular-nums text-[var(--text-secondary)] hover:text-[var(--accent)]"
              aria-label="Reset lyric timing offset"
              title="Reset lyric timing offset"
            >
              {formatOffsetSec(userOffsetMs)}
            </button>
            <button
              type="button"
              onclick={() => nudgeOffset(250)}
              class="p-1 rounded-full text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              aria-label="Advance lyrics by 0.25s"
              title="Advance lyrics (+0.25s)"
            >
              <Plus size={11} />
            </button>
          </div>
        {/if}
        {#if manualScrollLock && lyrics.synced}
          <button
            type="button"
            onclick={resyncScroll}
            class="inline-flex items-center gap-1 px-2.5 py-1 rounded-full text-xs font-medium btn-tactile bg-[var(--color-surface-2)] border border-[var(--border)] text-[var(--accent)]"
          >
            <RotateCcw size={12} />
            Sync to lyric
          </button>
        {/if}
      </div>
    </div>
  {/if}

  <div
    bind:this={scrollContainer}
    onwheel={engageManualScrollLock}
    class="flex-1 min-h-0 overflow-y-auto scrollbar-hide {compact ? 'py-2' : 'py-6'}"
  >
    {#if !track}
      <div
        class="flex flex-col items-center justify-center py-12 text-center text-[var(--text-muted)]"
      >
        <Mic2 size={32} class="mb-2 opacity-50" />
        <p class="text-sm">Start playing a track to view lyrics.</p>
      </div>
    {:else if loading}
      <div class="space-y-3 py-2" aria-live="polite">
        {#each Array(8) as _, i (i)}
          <div
            class="h-4 rounded animate-pulse bg-[var(--color-surface-3)]"
            style="width: {68 + ((i * 11) % 28)}%;"
          ></div>
        {/each}
      </div>
    {:else if !lyrics || lyrics.line.length === 0}
      <div
        class="flex flex-col items-center justify-center py-12 text-center px-4 text-[var(--text-muted)]"
      >
        <Mic2 size={32} class="mb-3 opacity-50" />
        <p class="text-sm text-[var(--text-secondary)]">No lyrics available for this track.</p>
        {#if !capabilities.supportsLyrics}
          <p class="meta mt-1.5 text-[var(--text-muted)]">
            Your server does not report embedded lyrics. External fallback can be enabled in
            Settings.
          </p>
        {/if}
      </div>
    {:else}
      <div
        class={compact
          ? 'space-y-2.5 text-left'
          : immersive
            ? 'space-y-4 text-left max-w-lg mx-auto px-1'
            : 'space-y-4 text-center max-w-lg mx-auto'}
      >
        {#each lyrics.line as line, i (i)}
          {#if lyrics.synced && line.start != null}
            {@const isActive = i === activeLineIndex}
            {@const focusTier = immersive
              ? classifyLyricLineFocus(i, activeLineIndex)
              : 'untracked'}
            {@const activeWord = activeWordIdxForLine(line.words, isActive)}
            <button
              type="button"
              data-lyric-index={i}
              onclick={() => seekToLine(line.start)}
              aria-label={line.value || 'Instrumental'}
              aria-current={isActive ? 'true' : undefined}
              class="block w-full {compact || immersive
                ? 'text-left'
                : 'text-center'} rounded-xl px-2 py-1.5 hover:bg-[var(--track-row-bg-hover)] cursor-pointer {compact
                ? 'text-sm leading-relaxed transition-colors duration-base'
                : immersive
                  ? `text-xl sm:text-2xl font-bold tracking-tight leading-snug lyric-line-sing ${
                      focusTier === 'active'
                        ? 'lyric-line-active'
                        : focusTier === 'near'
                          ? 'lyric-line-near'
                          : focusTier === 'far'
                            ? 'lyric-line-far'
                            : 'text-[var(--text-primary)]/75'
                    }`
                  : 'text-lg leading-relaxed transition-colors duration-base'} {!immersive
                ? isActive
                  ? 'text-[var(--text-primary)] font-semibold'
                  : 'text-[var(--text-tertiary)]'
                : ''}"
            >
              {#if line.words && line.words.length > 0}
                {#each line.words as word, wIdx (`${i}-${wIdx}`)}
                  <span
                    class={isActive && wIdx <= activeWord
                      ? wIdx === activeWord
                        ? 'text-[var(--accent)]'
                        : 'text-[var(--text-primary)]'
                      : isActive
                        ? 'text-[var(--text-secondary)]'
                        : ''}
                  >
                    {word.text}{wIdx < line.words.length - 1 ? ' ' : ''}
                  </span>
                {/each}
              {:else}
                {line.value || '♪'}
              {/if}
            </button>
          {:else}
            <p
              data-lyric-index={i}
              class="leading-relaxed px-2 py-0.5 text-[var(--text-secondary)] {compact
                ? 'text-sm'
                : 'text-base'}"
            >
              {line.value}
            </p>
          {/if}
        {/each}
      </div>
    {/if}
  </div>
</div>
