<script lang="ts">
  import { auth } from '$lib/stores/auth.svelte';
  import { player } from '$lib/stores/player.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import type { PlayedTrackRow, TrackRow } from '$lib/services/types';
  import Artwork from '$lib/components/Common/Artwork.svelte';
  import { Play, Pause, Disc3 } from '@lucide/svelte';
  import { formatDuration } from '$lib/utils/format';

  let { playHistory = [] }: { playHistory?: PlayedTrackRow[] } = $props();

  const recentRow = $derived(playHistory[0] ?? null);
  const current = $derived(player.currentTrack);
  const isResumableSession = $derived(Boolean(current));

  function toTrack(row: PlayedTrackRow): TrackRow {
    return {
      id: row.id,
      title: row.title,
      album: row.album,
      artist: row.artist,
      track: null,
      year: null,
      genre: null,
      cover_art: row.cover_art,
      size: null,
      duration: row.duration,
      bit_rate: null,
      path: null,
      album_id: null,
      artist_id: null,
      starred: null,
    };
  }

  function handleAction() {
    if (current) {
      player.togglePlay();
      return;
    }
    if (recentRow) {
      const queue = playHistory.map(toTrack);
      const first = queue[0];
      if (first) void player.playTrack(first, queue);
    }
  }

  const coverUrl = $derived(
    current
      ? getCoverArtUrl(auth, current.cover_art, '300')
      : recentRow
        ? getCoverArtUrl(auth, recentRow.cover_art, '300')
        : null,
  );
  const title = $derived(current?.title ?? recentRow?.title ?? null);
  const subtitle = $derived(
    current?.artist || (recentRow ? recentRow.artist || recentRow.album || '' : ''),
  );
  const eyebrow = $derived(
    current ? (player.isPlaying ? 'Now Playing' : 'Paused Session') : 'Recently Played',
  );
  const sectionLabel = $derived(isResumableSession ? 'Continue Listening' : 'Recently Played');
  const durationLabel = $derived(
    current
      ? `${formatDuration(player.currentTime)} / ${formatDuration(player.duration || current.duration)}`
      : recentRow
        ? formatDuration(recentRow.duration)
        : '',
  );
</script>

{#if title}
  <section
    class="mb-10 rounded-2xl p-5 sm:p-6 border border-[var(--border)] bg-[var(--color-surface-2)] flex flex-col sm:flex-row sm:items-center gap-5"
    aria-label={sectionLabel}
  >
    <Artwork
      src={coverUrl}
      alt={title}
      fallbackIcon={Disc3}
      fadeIn={false}
      className="w-20 h-20 sm:w-24 sm:h-24 rounded-xl shrink-0 shadow-lg"
    />
    <div class="min-w-0 flex-1">
      <p class="eyebrow mb-1 text-[var(--text-muted)]">{eyebrow}</p>
      <h2 class="heading heading-2 heading-serif truncate text-[var(--text-primary)]">{title}</h2>
      {#if subtitle}
        <p class="text-sm truncate mt-0.5 text-[var(--text-secondary)]">{subtitle}</p>
      {/if}
      {#if durationLabel}
        <p class="meta mt-1.5 tabular-nums text-[var(--text-muted)]">{durationLabel}</p>
      {/if}
    </div>
    <button
      type="button"
      onclick={handleAction}
      class="btn btn-primary rounded-full px-5 py-2.5 text-sm font-semibold shrink-0 flex items-center gap-2 self-start sm:self-center touch-44"
      aria-label={current
        ? player.isPlaying
          ? `Pause ${title}`
          : `Resume ${title}`
        : `Play recent ${title}`}
    >
      {#if current && player.isPlaying}
        <Pause size={15} fill="currentColor" />
        Pause
      {:else}
        <Play size={15} fill="currentColor" />
        {current ? 'Resume' : 'Play'}
      {/if}
    </button>
  </section>
{/if}
