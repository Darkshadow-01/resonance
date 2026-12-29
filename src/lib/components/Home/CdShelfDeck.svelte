<script lang="ts">
  import type { AlbumRow, TrackRow } from '$lib/services/types';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { getTracksByAlbum } from '$lib/services/queries';
  import { auth } from '$lib/stores/auth.svelte';
  import { player } from '$lib/stores/player.svelte';
  import { formatDuration } from '$lib/utils/format';
  import { liquidSheen } from '$lib/actions/liquidGlass';
  import { Button, Kbd } from '$lib/components/ui';
  import { Play, Pause, ChevronLeft, ChevronRight, ArrowUpRight, ListPlus, Disc3 } from '@lucide/svelte';
  import { toast } from '$lib/stores/toast.svelte';

  let {
    albums = [],
    compact = false,
  }: {
    albums: AlbumRow[];
    compact?: boolean;
  } = $props();

  let selectedIndex = $state(0);
  let selectedTracks = $state<TrackRow[]>([]);
  let loadingTracks = $state(false);
  let loadSeq = 0;

  const visibleAlbums = $derived(compact ? albums.slice(0, 6) : albums);
  const activeAlbum = $derived(visibleAlbums[selectedIndex] ?? visibleAlbums[0] ?? null);
  const isPlayingActiveAlbum = $derived(
    Boolean(
      activeAlbum &&
        player.isPlaying &&
        player.currentTrack &&
        selectedTracks.some((t) => t.id === player.currentTrack?.id),
    ),
  );

  $effect(() => {
    if (selectedIndex >= visibleAlbums.length && visibleAlbums.length > 0) {
      selectedIndex = 0;
    }
  });

  $effect(() => {
    const album = activeAlbum;
    if (!album) {
      selectedTracks = [];
      return;
    }
    const seq = ++loadSeq;
    loadingTracks = true;
    void getTracksByAlbum(album.id)
      .then((rows) => {
        if (seq === loadSeq) selectedTracks = rows;
      })
      .catch(() => {
        if (seq === loadSeq) selectedTracks = [];
      })
      .finally(() => {
        if (seq === loadSeq) loadingTracks = false;
      });
  });

  function step(delta: number) {
    if (visibleAlbums.length === 0) return;
    selectedIndex = (selectedIndex + delta + visibleAlbums.length) % visibleAlbums.length;
  }

  async function playAlbum(startTrack?: TrackRow) {
    if (!activeAlbum) return;
    if (!startTrack && isPlayingActiveAlbum) {
      player.togglePlay();
      return;
    }
    let tracks = selectedTracks;
    if (tracks.length === 0) {
      tracks = await getTracksByAlbum(activeAlbum.id).catch(() => []);
    }
    if (startTrack) {
      await player.playTrack(startTrack, tracks);
    } else {
      await player.playCollection(tracks);
    }
  }

  async function queueAlbumNext() {
    if (!activeAlbum || selectedTracks.length === 0) return;
    const first = selectedTracks[0];
    if (!first) return;
    try {
      await player.playNextInQueue(first);
      toast.showToast({
        type: 'success',
        title: 'Queued next',
        message: `${first.title} — ${activeAlbum.artist}`,
      });
    } catch {
      toast.showToast({ type: 'error', title: 'Queue failed', message: 'Could not queue track.' });
    }
  }

  function handleDeckKeydown(e: KeyboardEvent) {
    const target = e.target;
    if (!(target instanceof Element) || !target.closest('[data-cd-shelf-deck]')) return;
    if (target.closest('input, textarea, select, [contenteditable="true"]')) return;
    if (e.key === 'ArrowLeft') {
      e.preventDefault();
      step(-1);
    } else if (e.key === 'ArrowRight') {
      e.preventDefault();
      step(1);
    }
  }
</script>

<svelte:window onkeydown={handleDeckKeydown} />

{#if visibleAlbums.length > 0 && activeAlbum}
  {@const activeCover = getCoverArtUrl(auth, activeAlbum.cover_art, '600')}
  <section
    aria-label="Interactive CD Shelf and Deck"
    class="mb-10 select-none"
    data-cd-shelf-deck
    tabindex="-1"
  >
    <!-- Header row -->
    <div class="flex flex-wrap items-center justify-between gap-3 mb-4">
      <div class="min-w-0">
        <h2
          class="text-2xl sm:text-[1.75rem] tracking-tight text-[var(--text-primary)] leading-tight"
          style:font-family="var(--font-display)"
        >
          {compact ? 'Record Shelf' : 'Listening Deck'}
        </h2>
        <p class="text-xs text-[var(--text-tertiary)] mt-0.5 flex items-center gap-2">
          <span>{visibleAlbums.length} {visibleAlbums.length === 1 ? 'pressing' : 'pressings'}</span>
          <span aria-hidden="true">·</span>
          <span class="hidden sm:inline-flex items-center gap-1">
            Use <Kbd>←</Kbd><Kbd>→</Kbd> to flip cases
          </span>
        </p>
      </div>

      <div class="flex items-center gap-2 shrink-0">
        <Button
          variant="glass"
          size="icon-sm"
          onclick={() => step(-1)}
          aria-label="Previous album on shelf"
        >
          <ChevronLeft size={15} />
        </Button>
        <Button
          variant="glass"
          size="icon-sm"
          onclick={() => step(1)}
          aria-label="Next album on shelf"
        >
          <ChevronRight size={15} />
        </Button>
        {#if compact}
          <Button variant="ghost" size="sm" href="/shelf">
            Open full shelf
            <ArrowUpRight size={14} />
          </Button>
        {/if}
      </div>
    </div>

    <!-- Active Liquid Glass Listening Deck -->
    <div
      use:liquidSheen
      class="lg-card rounded-[1.5rem] p-5 sm:p-7 mb-5 transition-all duration-300"
    >
      <div class="grid gap-6 {compact ? 'lg:grid-cols-[auto_1fr]' : 'lg:grid-cols-[auto_minmax(0,1fr)_minmax(0,1fr)]'} items-center">
        <!-- 3D Jewel Case + Optical CD peeking out -->
        <div class="relative flex items-center justify-center sm:justify-start pr-12 sm:pr-16 py-2 mx-auto lg:mx-0">
          <!-- Peeking optical disc -->
          <div
            aria-hidden="true"
            class="lg-cd absolute right-0 sm:right-2 w-36 h-36 sm:w-44 sm:h-44 transition-transform duration-500 ease-[cubic-bezier(0.16,1,0.3,1)] {isPlayingActiveAlbum
              ? 'translate-x-2 lg-cd-spinning'
              : '-translate-x-2 group-hover:translate-x-1'}"
          >
            <div class="absolute inset-[34%] rounded-full border border-[rgba(255,255,255,0.28)] bg-[rgba(20,18,16,0.92)] flex items-center justify-center">
              <span class="w-4 h-4 rounded-full bg-[var(--bg)] border border-[rgba(255,255,255,0.22)]"></span>
            </div>
          </div>

          <!-- Hinged glass jewel case -->
          <div class="lg-jewel relative z-10 w-40 h-40 sm:w-48 sm:h-48 overflow-hidden bg-[var(--color-surface-2)] flex">
            <!-- Left plastic hinge spine -->
            <div class="lg-jewel-spine w-3 shrink-0 h-full border-r border-[rgba(255,255,255,0.16)]" aria-hidden="true"></div>
            <div class="relative flex-1 h-full overflow-hidden">
              {#if activeCover}
                <img
                  src={activeCover}
                  alt={activeAlbum.name}
                  referrerpolicy="no-referrer"
                  class="w-full h-full object-cover scale-[1.03] transition-transform duration-500 ease-[cubic-bezier(0.16,1,0.3,1)]"
                />
              {:else}
                <div class="w-full h-full flex items-center justify-center bg-[var(--color-surface-3)] text-[var(--text-muted)]">
                  <Disc3 size={36} />
                </div>
              {/if}
            </div>
          </div>
        </div>

        <!-- Album copy & controls -->
        <div class="min-w-0 text-center lg:text-left">
          <div class="flex flex-wrap items-center justify-center lg:justify-start gap-2 text-xs text-[var(--text-tertiary)] mb-2">
            <span>{activeAlbum.artist}</span>
            {#if activeAlbum.year}
              <span aria-hidden="true">·</span>
              <span class="tabular-nums">{activeAlbum.year}</span>
            {/if}
            {#if activeAlbum.genre}
              <span aria-hidden="true">·</span>
              <span>{activeAlbum.genre}</span>
            {/if}
          </div>

          <h3
            class="text-3xl sm:text-4xl tracking-tight text-[var(--text-primary)] leading-[1.05] text-balance"
            style:font-family="var(--font-display)"
          >
            {activeAlbum.name}
          </h3>

          <p class="meta text-[var(--text-muted)] mt-2.5">
            {activeAlbum.song_count} {activeAlbum.song_count === 1 ? 'track' : 'tracks'}
            · {formatDuration(activeAlbum.duration ?? 0)}
            {#if selectedTracks[0]?.suffix}
              · {selectedTracks[0].suffix.toUpperCase()}
              {#if selectedTracks[0].bit_depth && selectedTracks[0].sampling_rate}
                {selectedTracks[0].bit_depth}-bit / {Math.round(selectedTracks[0].sampling_rate / 1000)}kHz
              {/if}
            {/if}
          </p>

          <div class="flex flex-wrap items-center justify-center lg:justify-start gap-2.5 mt-5">
            <Button variant="default" data-tour="play-album" onclick={() => void playAlbum()}>
              {#if isPlayingActiveAlbum}
                <Pause size={15} fill="currentColor" />
                Pause
              {:else}
                <Play size={15} fill="currentColor" />
                Play album
              {/if}
            </Button>
            <Button variant="glass" onclick={() => void queueAlbumNext()}>
              <ListPlus size={15} />
              Queue next
            </Button>
            <Button variant="ghost" href="/album/{activeAlbum.id}">
              Album page
              <ArrowUpRight size={14} />
            </Button>
          </div>
        </div>

        <!-- Inline tracklist preview on full Shelf route -->
        {#if !compact}
          <div class="min-w-0 border-t lg:border-t-0 lg:border-l border-[rgba(255,255,255,0.08)] pt-4 lg:pt-0 lg:pl-6">
            <p class="text-xs font-medium text-[var(--text-tertiary)] mb-2.5">Tracklist</p>
            {#if loadingTracks}
              <div class="space-y-2">
                {#each Array.from({ length: 4 }) as _, idx (idx)}
                  <div class="h-8 rounded-lg bg-[rgba(255,255,255,0.05)] animate-pulse"></div>
                {/each}
              </div>
            {:else if selectedTracks.length === 0}
              <p class="text-xs text-[var(--text-muted)]">No tracks cached for this release yet.</p>
            {:else}
              <ul class="space-y-0.5 max-h-[14rem] overflow-y-auto pr-1 scrollbar-hide">
                {#each selectedTracks as track, i (track.id)}
                  {@const current = player.currentTrack?.id === track.id}
                  <li>
                    <button
                      type="button"
                      onclick={() => void playAlbum(track)}
                      class="w-full flex items-center gap-3 px-2.5 py-2 rounded-lg text-left transition-colors cursor-pointer {current
                        ? 'bg-[var(--accent-tint)] text-[var(--text-primary)]'
                        : 'hover:bg-[rgba(255,255,255,0.06)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]'}"
                    >
                      <span class="meta tabular-nums w-5 text-center text-[var(--text-muted)] shrink-0">
                        {track.track ?? i + 1}
                      </span>
                      <span class="text-sm truncate flex-1 {current ? 'font-semibold text-[var(--accent)]' : ''}">
                        {track.title}
                      </span>
                      <span class="meta tabular-nums text-[var(--text-muted)] shrink-0">
                        {formatDuration(track.duration)}
                      </span>
                    </button>
                  </li>
                {/each}
              </ul>
            {/if}
          </div>
        {/if}
      </div>
    </div>

    <!-- Interactive Shelf Row of Jewel Cases -->
    <div class="flex items-end gap-3.5 sm:gap-4 overflow-x-auto pb-4 pt-2 px-1 scrollbar-hide snap-x snap-mandatory">
      {#each visibleAlbums as album, idx (album.id)}
        {@const cover = getCoverArtUrl(auth, album.cover_art, '300')}
        {@const isActive = idx === selectedIndex}
        <button
          type="button"
          onclick={() => (selectedIndex = idx)}
          class="group relative shrink-0 snap-start flex flex-col items-start text-left cursor-pointer focus-visible:outline-2 focus-visible:outline-[var(--accent)] focus-visible:outline-offset-4 rounded-xl transition-transform duration-300 ease-[cubic-bezier(0.16,1,0.3,1)] {isActive
            ? '-translate-y-2 scale-[1.03]'
            : 'opacity-78 hover:opacity-100 hover:-translate-y-1.5'}"
          aria-pressed={isActive}
          aria-label="Select {album.name} by {album.artist}"
        >
          <div
            class="lg-jewel w-28 h-28 sm:w-32 sm:h-32 overflow-hidden flex bg-[var(--color-surface-2)] {isActive
              ? 'ring-1 ring-[var(--accent)]/70'
              : ''}"
          >
            <div class="lg-jewel-spine w-2 shrink-0 h-full border-r border-[rgba(255,255,255,0.14)]" aria-hidden="true"></div>
            <div class="flex-1 h-full overflow-hidden">
              {#if cover}
                <img
                  src={cover}
                  alt=""
                  referrerpolicy="no-referrer"
                  class="w-full h-full object-cover scale-[1.03] transition-transform duration-500 ease-[cubic-bezier(0.16,1,0.3,1)] group-hover:scale-[1.08]"
                />
              {:else}
                <div class="w-full h-full flex items-center justify-center bg-[var(--color-surface-3)] text-[var(--text-muted)]">
                  <Disc3 size={22} />
                </div>
              {/if}
            </div>
          </div>
          <span class="mt-2.5 text-xs font-medium text-[var(--text-primary)] truncate w-28 sm:w-32">
            {album.name}
          </span>
          <span class="text-[11px] text-[var(--text-tertiary)] truncate w-28 sm:w-32">
            {album.artist}
          </span>
        </button>
      {/each}
    </div>

    <!-- Subtle glass shelf ledge -->
    <div
      aria-hidden="true"
      class="h-px w-full bg-gradient-to-r from-transparent via-[rgba(255,255,255,0.2)] to-transparent -mt-1"
    ></div>
  </section>
{/if}
