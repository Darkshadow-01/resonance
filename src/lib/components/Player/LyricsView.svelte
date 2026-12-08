<script lang="ts">
  import { onDestroy } from 'svelte';
  import { Mic2, RotateCcw } from '@lucide/svelte';
  import { player } from '$lib/stores/player.svelte';
  import { fetchLyrics, type StructuredLyrics } from '$lib/services/lyrics';
  import { capabilities } from '$lib/stores/capabilities.svelte';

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
  }: {
    track?: LyricsTrackInput | null;
    compact?: boolean;
  } = $props();

  let lyrics = $state<StructuredLyrics | null>(null);
  let loading = $state(false);
  let loadedTrackId = $state<string | null>(null);
  let scrollContainer: HTMLElement | undefined = $state();
  let manualScrollLock = $state(false);
  let lockTimeout: ReturnType<typeof setTimeout> | null = null;
  let fetchSeq = 0;

  $effect(() => {
    const id = track?.id ?? null;
    if (!id) {
      lyrics = null;
      loadedTrackId = null;
      loading = false;
      return;
    }
    if (loadedTrackId === id) return;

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

  const activeLineIndex = $derived.by(() => {
    if (!lyrics?.synced || !lyrics.line.length) return -1;
    const offset = lyrics.offset ?? 0;
    const nowMs = player.currentTime * 1000;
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
    const seconds = Math.max(0, (startMs + offset) / 1000);
    player.seek(seconds);
    resyncScroll();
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
    <div class="flex items-center justify-between pb-2 mb-1 border-b border-[var(--border-subtle)]">
      <span class="meta text-[var(--text-muted)]">
        {lyrics.synced ? 'Synced' : 'Plain text'} · {provenanceLabel}
      </span>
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
      <div class={compact ? 'space-y-2.5 text-left' : 'space-y-4 text-center max-w-lg mx-auto'}>
        {#each lyrics.line as line, i (i)}
          {#if lyrics.synced && line.start != null}
            {@const isActive = i === activeLineIndex}
            <button
              type="button"
              data-lyric-index={i}
              onclick={() => seekToLine(line.start)}
              aria-current={isActive ? 'true' : undefined}
              class="block w-full {compact
                ? 'text-left'
                : 'text-center'} transition-colors duration-base leading-relaxed rounded-lg px-2 py-1 hover:bg-[var(--track-row-bg-hover)] cursor-pointer {compact
                ? 'text-sm'
                : 'text-lg'} {isActive
                ? 'text-[var(--text-primary)] font-semibold'
                : 'text-[var(--text-tertiary)]'}"
            >
              {line.value || '♪'}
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
