<script lang="ts">
  import type { TrackRow } from '$lib/services/types';
  import { player } from '$lib/stores/player.svelte';
  import { downloads } from '$lib/stores/downloads.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import { formatDuration } from '$lib/utils/format';
  import { getPlaylists } from '$lib/services/queries';
  import { addTrackToPlaylist } from '$lib/services/playlists';
  import { toast } from '$lib/stores/toast.svelte';
  import { CloudCheck, ListPlus, ListMusic, Music } from '@lucide/svelte';
  import StarButton from '$lib/components/Common/StarButton.svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';

  let {
    track,
    index,
    queue = [],
  }: { track: TrackRow; index?: number; queue?: TrackRow[] } = $props();

  const isCurrent = $derived(player.currentTrack?.id === track.id);
  const coverUrl = $derived(getCoverArtUrl(auth, track.cover_art, '100'));
  const isDownloaded = $derived(downloads.downloadedTracks.some((t) => t.track_id === track.id));

  let showPlaylistMenu = $state(false);
  let playlists = $state<{ id: string; name: string }[]>([]);
  let isLoadingPlaylists = $state(false);
  let isAdding = $state(false);

  async function openPlaylistMenu() {
    if (showPlaylistMenu) {
      showPlaylistMenu = false;
      return;
    }
    showPlaylistMenu = true;
    if (playlists.length === 0 && !isLoadingPlaylists) {
      isLoadingPlaylists = true;
      try {
        const all = await getPlaylists();
        playlists = all.map((p) => ({ id: p.id, name: p.name }));
      } catch {
        playlists = [];
      } finally {
        isLoadingPlaylists = false;
      }
    }
  }

  async function addToPlaylist(playlistId: string, name: string) {
    if (isAdding) return;
    isAdding = true;
    try {
      const applied = await addTrackToPlaylist(playlistId, track.id);
      if (applied) {
        toast.showToast({ type: 'success', title: 'Added to playlist', message: name });
      }
      showPlaylistMenu = false;
    } catch (e: unknown) {
      toast.showToast({
        type: 'error',
        title: 'Add failed',
        message: e instanceof Error ? e.message : 'Could not add to playlist',
      });
    } finally {
      isAdding = false;
    }
  }
</script>

<!-- Grid columns are FIXED (2rem / 1fr / 3.5rem / 4.5rem) so header rows
     (album detail) stay aligned with data rows -->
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
  class="group track-row-grid px-4 py-2.5 rounded-lg transition-all duration-150 text-left w-full cursor-pointer hover:bg-[var(--track-row-bg-hover)] focus-visible:bg-[var(--track-row-bg-hover)]{isCurrent
    ? ' track-current'
    : ''}"
  aria-label="Play {track.title}"
>
  <!-- Track number / playing indicator -->
  <div
    class="w-8 text-center meta transition-colors duration-150"
    style={isCurrent
      ? 'color: var(--color-amber-400); font-weight: 500;'
      : 'color: var(--text-muted);'}
  >
    {#if isCurrent && player.isPlaying}
      <div class="now-playing-indicator mx-auto" style="--accent: var(--color-amber-400);">
        <span style="background: var(--color-amber-400);"></span>
        <span style="background: var(--color-amber-400);"></span>
        <span style="background: var(--color-amber-400);"></span>
        <span style="background: var(--color-amber-400);"></span>
      </div>
    {:else}
      <span class="group-hover:hidden">{index !== undefined ? index + 1 : track.track || '—'}</span>
      <span class="hidden group-hover:inline" style="color: var(--text-primary);">▶</span>
    {/if}
  </div>

  <!-- Cover art + title/artist -->
  <div class="min-w-0 flex items-center gap-3">
    <Artwork
      src={coverUrl}
      alt={track.title}
      fallbackIcon={Music}
      fadeIn={false}
      className="w-9 h-9 rounded-lg shrink-0"
    />
    <div class="min-w-0">
      <p
        class="text-sm truncate leading-snug transition-colors duration-150"
        style={isCurrent
          ? 'color: var(--color-amber-400); font-weight: 500;'
          : 'color: var(--text-primary);'}
      >
        {track.title}
      </p>
      <p class="text-xs truncate leading-snug mt-0.5" style="color: var(--text-tertiary);">
        {track.artist || ''}
      </p>
    </div>
    {#if isDownloaded}
      <CloudCheck size={14} class="shrink-0" style="color: var(--color-teal-400);" />
    {/if}
  </div>

  <!-- Duration -->
  <span class="meta text-right" style="color: var(--text-muted);">
    {formatDuration(track.duration)}
  </span>

  <!-- Star + Add to queue + Add to playlist.
       gap-3 (was gap-1): StarButton carries a 44px touch halo that reaches
       13px past its 18px box, so 4px of gap would have sat it on top of the
       playlist button (8px only halves that). The extra 8px comes out of the
       16px grid gap between the duration and action columns (the cluster is
       `justify-end` and overflows to the left), not out of the text: the
       1.2px it used to overflow becomes 9.2px, still 6.8px clear of the
       column edge. -->
  <div
    class="relative flex items-center gap-3 w-full justify-end"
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
    <button
      onclick={() => void openPlaylistMenu()}
      class="p-1 rounded opacity-0 group-hover:opacity-100 transition-opacity"
      style="color: var(--text-tertiary);"
      aria-label="Add {track.title} to playlist"
      aria-expanded={showPlaylistMenu}
      aria-haspopup="menu"
    >
      <ListMusic size={14} />
    </button>
    {#if showPlaylistMenu}
      <div
        class="absolute right-0 top-full z-20 mt-1 min-w-44 max-h-56 overflow-y-auto rounded-lg border p-1 shadow-xl"
        style="background: var(--color-surface-2); border-color: var(--border);"
        role="menu"
        aria-label="Choose playlist"
      >
        {#if isLoadingPlaylists}
          <p class="px-3 py-2 text-sm" style="color: var(--text-tertiary);">Loading…</p>
        {:else if playlists.length === 0}
          <p class="px-3 py-2 text-sm" style="color: var(--text-tertiary);">No playlists yet</p>
        {:else}
          {#each playlists as pl (pl.id)}
            <button
              type="button"
              role="menuitem"
              disabled={isAdding}
              onclick={() => void addToPlaylist(pl.id, pl.name)}
              class="w-full text-left px-3 py-3 text-sm rounded-md transition-colors hover:bg-white/10 truncate"
              style="color: var(--text-primary);"
            >
              {pl.name}
            </button>
          {/each}
        {/if}
      </div>
    {/if}
    <StarButton id={track.id} type="track" starred={!!track.starred} />
  </div>
</div>
