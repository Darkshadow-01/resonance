<script lang="ts">
  /**
   * The queue's rows and its empty state — the presentation the `/queue` page
   * and the in-player sheet share.
   *
   * The launch review's item 8 found the queue to be one visual object doing
   * two jobs: the page and the sheet were the same component nested in
   * different chrome. The data presentation (this file) is shared; the chrome
   * around it — the sheet's "Up Next" heading vs the page's title bar — is not.
   */
  import { player } from '$lib/stores/player.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import { formatDuration } from '$lib/utils/format';
  import { X, Music, ChevronUp, ChevronDown } from '@lucide/svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';
</script>

{#if player.queue.length === 0}
  <!-- A hand-rolled version of this lived here: an icon, a muted `<p>`, and no
       `role="status"`, so the one moment a screen-reader user most needs to be
       told what happened went unannounced. It is now the same component the
       routes use, which announces, and offers the remedy rather than only the
       diagnosis. -->
  <div class="flex-1 flex items-center justify-center min-h-0 w-full">
    <EmptyState
      size="section"
      icon={Music}
      title="Queue is empty"
      description="Tracks you play from your library land here."
      action={{ label: 'Browse your library', href: '/' }}
    />
  </div>
{:else}
  <div class="flex-1 overflow-y-auto space-y-0.5 min-h-0" role="list" aria-label="Queue">
    {#each player.queue as track, i (track.id + '-' + i)}
      {@const isCurrent = player.currentTrack?.id === track.id}
      {@const trackCover = getCoverArtUrl(auth, track.cover_art, '60')}
      <div
        class="flex items-center gap-3 p-2 rounded-lg transition-colors group hover:bg-[var(--track-row-bg-hover)]"
        role="listitem"
        aria-current={isCurrent ? 'true' : undefined}
        style={isCurrent ? 'background: var(--track-row-bg-active);' : 'background: transparent;'}
      >
        <div class="w-6 text-center">
          {#if isCurrent && player.isPlaying}
            <div class="flex items-center justify-center gap-0.5" aria-hidden="true">
              <div
                class="w-0.5 h-3 rounded-full animate-pulse"
                style="background: var(--accent);"
              ></div>
              <div
                class="w-0.5 h-4 rounded-full animate-pulse"
                style="background: var(--accent); animation-delay: 0.15s;"
              ></div>
              <div
                class="w-0.5 h-2 rounded-full animate-pulse"
                style="background: var(--accent); animation-delay: 0.3s;"
              ></div>
            </div>
          {:else}
            <span class="meta" style="color: var(--text-secondary);">{i + 1}</span>
          {/if}
        </div>

        <Artwork
          src={trackCover}
          alt={track.title}
          fallbackIcon={Music}
          fadeIn={false}
          className="w-9 h-9 rounded-lg shrink-0"
        />

        <button
          onclick={() => player.playQueuedTrack(track, player.queue)}
          class="flex-1 min-w-0 text-left touch-44"
          title="{track.title}{track.artist ? ` — ${track.artist}` : ''}"
        >
          <p
            class="text-sm truncate"
            title={track.title}
            style={isCurrent
              ? 'color: var(--accent-light); font-weight: 500;'
              : 'color: var(--text-primary);'}
          >
            {track.title}
          </p>
          <p
            class="text-xs truncate"
            title={track.artist || undefined}
            style="color: var(--text-tertiary);"
          >
            {track.artist || ''}
          </p>
        </button>

        <span class="meta shrink-0" style="color: var(--text-secondary);">
          {formatDuration(track.duration)}
        </span>

        <!-- Ticket 19 — playback gave up on this track: the skip is shown,
             never silent. Optional chain: player-store test doubles don't
             model the field. -->
        {#if player.skippedTrackIds?.includes(track.id)}
          <span
            class="meta shrink-0 px-1.5 py-0.5 rounded"
            style="background: var(--color-surface-2); color: var(--text-tertiary);"
          >
            Skipped
          </span>
        {/if}

        <!-- Reorder controls.
             Names carry the track title: "Move up" alone is meaningless when
             a screen reader is reading a list of ten identically-labelled
             pairs. aria-disabled (not `disabled`) keeps the first/last
             control in the tab order so focus is never dropped mid-list —
             the handler guards the no-op instead. -->
        <div
          class="flex flex-col opacity-0 group-hover:opacity-100 focus-within:opacity-100 [@media(hover:none)]:opacity-100 transition-opacity shrink-0"
        >
          <button
            onclick={() => {
              if (i === 0) return;
              player.moveTrack(i, i - 1);
            }}
            aria-disabled={i === 0 ? 'true' : undefined}
            class="p-0.5 aria-disabled:opacity-30 aria-disabled:cursor-not-allowed"
            style="color: var(--text-tertiary);"
            aria-label="Move {track.title} up"
          >
            <ChevronUp size={12} />
          </button>
          <button
            onclick={() => {
              if (i === player.queue.length - 1) return;
              player.moveTrack(i, i + 1);
            }}
            aria-disabled={i === player.queue.length - 1 ? 'true' : undefined}
            class="p-0.5 aria-disabled:opacity-30 aria-disabled:cursor-not-allowed"
            style="color: var(--text-tertiary);"
            aria-label="Move {track.title} down"
          >
            <ChevronDown size={12} />
          </button>
        </div>

        <button
          onclick={() => player.removeFromQueue(i)}
          class="opacity-0 group-hover:opacity-100 focus-visible:opacity-100 [@media(hover:none)]:opacity-100 transition-opacity shrink-0"
          style="color: var(--text-tertiary);"
          aria-label="Remove {track.title} from queue"
        >
          <X size={14} />
        </button>
      </div>
      {#if isCurrent && i < player.queue.length - 1}
        <div
          class="px-2 pt-3 pb-1 flex items-center gap-2 text-2xs uppercase tracking-wider text-[var(--text-muted)]"
        >
          <span>Up Next</span>
          <span class="flex-1 h-px bg-[var(--border-subtle)]" aria-hidden="true"></span>
        </div>
      {/if}
    {/each}
  </div>
{/if}
