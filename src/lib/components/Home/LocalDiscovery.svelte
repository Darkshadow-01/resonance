<script lang="ts">
  import { Play, BarChart3, Disc3, Calendar, Tag } from '@lucide/svelte';
  import { player } from '$lib/stores/player.svelte';
  import * as queries from '$lib/services/queries';
  import type {
    AlbumRow,
    LocalDiscoveryData,
    PlayedTrackRow,
    TrackRow,
  } from '$lib/services/types';
  import { computeListeningStats, computeLocalMixes } from '$lib/services/localMixes';
  import AlbumCard from '$lib/components/Library/AlbumCard.svelte';

  let {
    albums = [],
    starredTracks = [],
    playHistory = [],
  }: {
    albums?: AlbumRow[];
    starredTracks?: TrackRow[];
    playHistory?: PlayedTrackRow[];
  } = $props();

  let discovery = $state<LocalDiscoveryData | null>(null);

  $effect(() => {
    const refreshKey = `${albums.length}:${playHistory.length}:${playHistory.reduce((s, r) => s + r.play_count, 0)}:${starredTracks.length}`;
    void refreshKey;
    let fetchDiscovery: (() => Promise<LocalDiscoveryData>) | undefined;
    try {
      const candidate = (queries as Record<string, unknown>).getLocalDiscovery;
      if (typeof candidate === 'function') {
        fetchDiscovery = candidate as () => Promise<LocalDiscoveryData>;
      }
    } catch {
      fetchDiscovery = undefined;
    }
    if (!fetchDiscovery) {
      discovery = null;
      return;
    }
    let active = true;
    void fetchDiscovery()
      .then((res) => {
        if (!active) return;
        discovery = res;
      })
      .catch(() => {
        if (!active) return;
        discovery = null;
      });
    return () => {
      active = false;
    };
  });

  const mixes = $derived.by(() => {
    if (discovery && discovery.mixes.length > 0) {
      return discovery.mixes;
    }
    return computeLocalMixes({
      libraryTracks: [],
      playHistory,
      starredTracks,
    });
  });

  const forgottenAlbums = $derived(discovery?.forgotten_albums ?? []);
  const decades = $derived(discovery?.decades ?? []);
  const topGenres = $derived(discovery?.top_genres ?? []);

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

{#if forgottenAlbums.length > 0}
  <section class="mb-10" aria-label="Forgotten Albums">
    <div class="flex items-baseline justify-between mb-4">
      <div>
        <p class="eyebrow text-[var(--text-muted)]">Dust off a sleeve</p>
        <h2 class="heading heading-2 heading-serif">Forgotten Albums</h2>
      </div>
      <a
        href="/?tab=albums"
        class="text-xs font-medium text-[var(--text-secondary)] hover:text-[var(--accent)] transition-colors no-underline"
      >
        Browse all
      </a>
    </div>
    <div class="grid grid-cols-2 md:grid-cols-3 desktop:grid-cols-5 gap-6">
      {#each forgottenAlbums.slice(0, 5) as album (album.id)}
        <AlbumCard {album} />
      {/each}
    </div>
  </section>
{/if}

{#if decades.length > 0 || topGenres.length > 0}
  <section class="mb-10" aria-label="Browse by Era and Genre">
    <div class="grid grid-cols-1 md:grid-cols-2 gap-4">
      {#if decades.length > 0}
        <div
          class="rounded-2xl p-4 bg-[var(--color-surface-2)] border border-[var(--border)]"
        >
          <div class="flex items-center gap-2 mb-3">
            <Calendar size={15} class="text-[var(--accent)]" aria-hidden="true" />
            <h2 class="eyebrow text-[var(--text-secondary)]">By Decade</h2>
          </div>
          <div class="flex flex-wrap gap-2">
            {#each decades as d (d.decade)}
              <a
                href="/search?decade={d.decade}"
                class="inline-flex items-center gap-2 px-3 py-1.5 rounded-lg text-xs font-medium no-underline transition-colors bg-[var(--bg-elevated)] border border-[var(--border)] text-[var(--text-primary)] hover:border-[var(--border-strong)]"
              >
                <span>{d.decade}s</span>
                <span class="meta tabular-nums text-[var(--text-tertiary)]">{d.album_count}</span>
              </a>
            {/each}
          </div>
        </div>
      {/if}

      {#if topGenres.length > 0}
        <div
          class="rounded-2xl p-4 bg-[var(--color-surface-2)] border border-[var(--border)]"
        >
          <div class="flex items-center gap-2 mb-3">
            <Tag size={15} class="text-[var(--accent)]" aria-hidden="true" />
            <h2 class="eyebrow text-[var(--text-secondary)]">Top Genres</h2>
          </div>
          <div class="flex flex-wrap gap-2">
            {#each topGenres as g (g.genre)}
              <a
                href="/search?genre={encodeURIComponent(g.genre)}"
                class="inline-flex items-center gap-2 px-3 py-1.5 rounded-lg text-xs font-medium no-underline transition-colors bg-[var(--bg-elevated)] border border-[var(--border)] text-[var(--text-primary)] hover:border-[var(--border-strong)]"
              >
                <span>{g.genre}</span>
                <span class="meta tabular-nums text-[var(--text-tertiary)]">{g.album_count}</span>
              </a>
            {/each}
          </div>
        </div>
      {/if}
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
