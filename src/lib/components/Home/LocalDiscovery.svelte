<script lang="ts">
  import { Play, BarChart3, Disc3 } from '@lucide/svelte';
  import { player } from '$lib/stores/player.svelte';
  import * as queries from '$lib/services/queries';
  import type { AlbumRow, PlayedTrackRow, TrackRow } from '$lib/services/types';
  import {
    computeListeningStats,
    computeLocalMixes,
    selectAlbumsForLocalMixes,
  } from '$lib/services/localMixes';

  let {
    albums = [],
    starredTracks = [],
    playHistory = [],
  }: {
    albums?: AlbumRow[];
    starredTracks?: TrackRow[];
    playHistory?: PlayedTrackRow[];
  } = $props();

  let sampledTracks = $state<TrackRow[]>([]);
  let loadedAlbumIds = '';

  $effect(() => {
    const picked = selectAlbumsForLocalMixes(albums, 10);
    const key = picked.map((a) => a.id).join(',');
    if (key === loadedAlbumIds) return;
    loadedAlbumIds = key;
    if (picked.length === 0) {
      sampledTracks = [];
      return;
    }
    let active = true;
    void Promise.all(
      picked.map((a) => queries.getTracksByAlbum?.(a.id).catch(() => []) ?? Promise.resolve([])),
    ).then((batches) => {
      if (!active) return;
      sampledTracks = batches.flat();
    });
    return () => {
      active = false;
    };
  });

  const mixes = $derived(
    computeLocalMixes({
      libraryTracks: sampledTracks,
      playHistory,
      starredTracks,
    }),
  );

  const stats = $derived(computeListeningStats(playHistory));

  function playMix(tracks: TrackRow[]) {
    const first = tracks[0];
    if (!first) return;
    void player.playTrack(first, tracks);
  }
</script>

{#if mixes.length > 0}
  <section class="mb-10" aria-label="Local Mixes">
    <div class="flex items-baseline justify-between mb-4">
      <div>
        <p class="eyebrow text-[var(--text-muted)]">Built from your library</p>
        <h2 class="heading heading-2 heading-serif">Local Mixes</h2>
      </div>
    </div>
    <div class="grid grid-cols-1 md:grid-cols-3 gap-4">
      {#each mixes as mix (mix.id)}
        <div
          class="rounded-2xl p-4 bg-[var(--color-surface-2)] border border-[var(--border)] flex flex-col justify-between gap-4"
        >
          <div>
            <div class="flex items-center justify-between gap-2">
              <div class="flex items-center gap-2 min-w-0">
                <Disc3 size={15} class="text-[var(--accent)] shrink-0" aria-hidden="true" />
                <h3 class="text-sm font-semibold text-[var(--text-primary)] truncate">
                  {mix.title}
                </h3>
              </div>
              <span class="meta tabular-nums text-[var(--text-muted)] shrink-0">
                {mix.tracks.length} tracks
              </span>
            </div>
            <p class="text-xs mt-1.5 text-[var(--text-tertiary)]">{mix.rule}</p>
          </div>
          <button
            type="button"
            onclick={() => playMix(mix.tracks)}
            class="btn btn-secondary rounded-full px-4 py-2 text-xs font-medium self-start inline-flex items-center gap-1.5 touch-44"
            aria-label="Play mix: {mix.title}"
          >
            <Play size={13} fill="currentColor" />
            Play mix
          </button>
        </div>
      {/each}
    </div>
  </section>
{/if}

<section class="mb-10" aria-label="Listening Stats">
  <div class="rounded-2xl p-5 bg-[var(--color-surface-2)] border border-[var(--border)]">
    <div class="flex items-center gap-2 mb-3">
      <BarChart3 size={15} class="text-[var(--accent)]" aria-hidden="true" />
      <h2 class="eyebrow text-[var(--text-secondary)]">Listening Stats</h2>
    </div>
    {#if stats.totalPlays > 0}
      <dl class="grid grid-cols-1 sm:grid-cols-3 gap-4">
        <div>
          <dt class="meta text-[var(--text-tertiary)]">Local plays</dt>
          <dd class="text-xl font-semibold tabular-nums text-[var(--text-primary)] mt-0.5">
            {stats.totalPlays}
          </dd>
        </div>
        <div>
          <dt class="meta text-[var(--text-tertiary)]">Time listened</dt>
          <dd class="text-xl font-semibold tabular-nums text-[var(--text-primary)] mt-0.5">
            {stats.totalMinutes >= 60
              ? `${Math.floor(stats.totalMinutes / 60)}h ${stats.totalMinutes % 60}m`
              : `${stats.totalMinutes}m`}
          </dd>
        </div>
        <div>
          <dt class="meta text-[var(--text-tertiary)]">Top artists</dt>
          <dd class="text-xs text-[var(--text-secondary)] mt-1 truncate">
            {stats.topArtists.length > 0
              ? stats.topArtists.map((a) => `${a.artist} (${a.plays})`).join(' · ')
              : `${stats.uniqueTracks} unique tracks`}
          </dd>
        </div>
      </dl>
    {:else}
      <p class="text-xs text-[var(--text-tertiary)]">
        Play tracks to build your local play count, listening time, and top artists summary.
      </p>
    {/if}
  </div>
</section>
