<script lang="ts">
  import { auth } from '$lib/stores/auth.svelte';
  import { player } from '$lib/stores/player.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import type { PlayedTrackRow, TrackRow } from '$lib/services/types';
  import Artwork from '$lib/components/Common/Artwork.svelte';
  import { liquidSheen } from '$lib/actions/liquidGlass';
  import { Button } from '$lib/components/ui';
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
    use:liquidSheen
    class="lg-card mb-8 rounded-[1.5rem] flex flex-col sm:flex-row sm:items-center sm:p-5 sm:gap-5 relative"
    aria-label={sectionLabel}
  >
    <div
      class="lg-jewel relative w-full aspect-[16/10] sm:w-24 sm:h-24 sm:aspect-square overflow-hidden shrink-0 flex"
    >
      <div class="lg-jewel-spine hidden sm:block w-2 shrink-0 h-full border-r border-[rgba(255,255,255,0.14)]" aria-hidden="true"></div>
      <div class="relative flex-1 h-full overflow-hidden">
        <Artwork
          src={coverUrl}
          alt={title}
          fallbackIcon={Disc3}
          fadeIn={false}
          className="w-full h-full"
        />
      </div>
      <div
        class="sm:hidden absolute inset-0 pointer-events-none"
        style="background: linear-gradient(to top, rgba(20, 18, 16, 0.92) 0%, rgba(20, 18, 16, 0.35) 55%, transparent 100%);"
        aria-hidden="true"
      ></div>
    </div>

    <div
      class="min-w-0 flex-1 px-4 pb-4 -mt-14 relative z-10 sm:p-0 sm:mt-0 flex items-end sm:items-center justify-between gap-3"
    >
      <div class="min-w-0 flex-1">
        <p class="text-xs text-[var(--text-secondary)] sm:text-[var(--text-tertiary)] mb-0.5">
          {eyebrow}
        </p>
        <h2 class="heading heading-2 heading-serif truncate text-[var(--text-primary)]">{title}</h2>
        {#if subtitle}
          <p class="text-sm truncate mt-0.5 text-[var(--text-secondary)]">{subtitle}</p>
        {/if}
        {#if durationLabel}
          <p class="meta mt-1 tabular-nums text-[var(--text-muted)]">{durationLabel}</p>
        {/if}
      </div>

      <Button
        variant="default"
        onclick={handleAction}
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
      </Button>
    </div>
  </section>
{/if}

