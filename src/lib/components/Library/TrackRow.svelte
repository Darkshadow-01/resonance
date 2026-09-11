<script lang="ts">
  import type { TrackRow } from '$lib/services/types';
  import { player } from '$lib/stores/player.svelte';
  import { downloads } from '$lib/stores/downloads.svelte';
  import { getCoverArtUrl, handleImageError } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import { formatDuration } from '$lib/utils/format';
  import { Music, CloudCheck, ListPlus } from '@lucide/svelte';
  import StarButton from '$lib/components/Common/StarButton.svelte';

  let {
    track,
    index,
    queue = [],
  }: { track: TrackRow; index?: number; queue?: TrackRow[] } = $props();

  const isCurrent = $derived(player.currentTrack?.id === track.id);
  const coverUrl = $derived(getCoverArtUrl(auth, track.cover_art, '100'));
  const isDownloaded = $derived(downloads.downloadedTracks.some((t) => t.track_id === track.id));
</script>

<div
  role="button"
  tabindex="0"
  onclick={() => player.playTrack(track, queue.length > 0 ? queue : [track])}
  onkeydown={(e) => {
    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      player.playTrack(track, queue.length > 0 ? queue : [track]);
    }
  }}
  class="group grid grid-cols-[auto_1fr_auto_auto] gap-4 px-4 py-2.5 rounded-lg transition-all duration-150 text-left items-center w-full cursor-pointer"
  style={isCurrent ? 'background: var(--track-row-bg-active);' : 'background: transparent;'}
  onmouseenter={(e) => {
    if (!isCurrent) e.currentTarget.style.background = 'var(--track-row-bg-hover)';
  }}
  onmouseleave={(e) => {
    if (!isCurrent) e.currentTarget.style.background = 'transparent';
  }}
  aria-label="Play {track.title}"
>
  <!-- Track number / playing indicator -->
  <div
    class="w-8 text-center text-sm tabular-nums transition-colors duration-150"
    style={isCurrent ? 'color: var(--accent); font-weight: 500;' : 'color: var(--text-muted);'}
  >
    {#if isCurrent && player.isPlaying}
      <svg
        xmlns="http://www.w3.org/2000/svg"
        width="14"
        height="14"
        viewBox="0 0 24 24"
        fill="currentColor"
        class="mx-auto"
      >
        <rect x="6" y="4" width="4" height="16" />
        <rect x="14" y="4" width="4" height="16" />
      </svg>
    {:else}
      <span class="group-hover:hidden">{index !== undefined ? index + 1 : track.track || '—'}</span>
      <span class="hidden group-hover:inline" style="color: var(--text-primary);">▶</span>
    {/if}
  </div>

  <!-- Cover art + title/artist -->
  <div class="min-w-0 flex items-center gap-3">
    <div
      class="w-9 h-9 rounded-lg overflow-hidden shrink-0 flex items-center justify-center"
      style="background: var(--bg-elevated);"
    >
      {#if coverUrl}
        <img
          src={coverUrl}
          alt={track.title}
          class="w-full h-full object-cover"
          loading="lazy"
          onerror={handleImageError}
        />
      {:else}
        <Music size={14} style="color: var(--text-muted);" />
      {/if}
    </div>
    <div class="min-w-0">
      <p
        class="text-sm truncate leading-snug transition-colors duration-150"
        style={isCurrent
          ? 'color: var(--accent); font-weight: 500;'
          : 'color: var(--text-primary);'}
      >
        {track.title}
      </p>
      <p class="text-xs truncate leading-snug mt-0.5" style="color: var(--text-tertiary);">
        {track.artist || ''}
      </p>
    </div>
    {#if isDownloaded}
      <CloudCheck size={14} class="shrink-0" style="color: var(--success-light);" />
    {/if}
  </div>

  <!-- Duration -->
  <span class="text-sm tabular-nums tabular-nums" style="color: var(--text-muted);">
    {formatDuration(track.duration)}
  </span>

  <!-- Star + Add to queue -->
  <div
    class="flex items-center gap-1"
    role="none"
    onclick={(e) => e.stopPropagation()}
    onkeydown={(e) => e.stopPropagation()}
  >
    <button
      onclick={() => player.addToQueue(track)}
      class="p-1 rounded opacity-0 group-hover:opacity-100 transition-opacity"
      style="color: var(--text-tertiary);"
      aria-label="Add {track.title} to queue"
    >
      <ListPlus size={14} />
    </button>
    <StarButton id={track.id} type="track" starred={!!track.starred} />
  </div>
</div>
