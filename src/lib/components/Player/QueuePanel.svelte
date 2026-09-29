<script lang="ts">
  import { player } from '$lib/stores/player.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import { formatDuration } from '$lib/utils/format';
  import { X, Music, ChevronUp, ChevronDown, Trash2 } from '@lucide/svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';
</script>

<div class="w-full max-w-md mx-auto h-full flex flex-col">
  <div class="flex items-center justify-between mb-4">
    <h3 class="heading heading-3 heading-serif">Up Next</h3>
    <div class="flex items-center gap-3">
      {#if player.queue.length > 0}
        <!-- Real 44px box rather than a touch halo: the header is the first
             row of a scroll container, so a halo would be clipped at the top
             and the effective target would never reach 44px. -->
        <button
          onclick={() => player.clearQueue()}
          class="text-sm transition-colors min-h-11 min-w-11 inline-flex items-center justify-center"
          style="color: var(--text-tertiary);"
          aria-label="Clear queue"
        >
          <Trash2 size={14} />
        </button>
      {/if}
      <span class="text-sm" style="color: var(--text-tertiary);">{player.queue.length} tracks</span>
    </div>
  </div>

  {#if player.queue.length === 0}
    <div class="flex-1 flex flex-col items-center justify-center" style="color: var(--text-muted);">
      <Music size={32} class="mb-3" />
      <p class="text-sm">Queue is empty</p>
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
              <span class="meta" style="color: var(--text-muted);">{i + 1}</span>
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
          >
            <p
              class="text-sm truncate"
              style={isCurrent
                ? 'color: var(--accent-light); font-weight: 500;'
                : 'color: var(--text-primary);'}
            >
              {track.title}
            </p>
            <p class="text-xs truncate" style="color: var(--text-tertiary);">
              {track.artist || ''}
            </p>
          </button>

          <span class="meta shrink-0" style="color: var(--text-muted);">
            {formatDuration(track.duration)}
          </span>

          <!-- Reorder controls -->
          <div
            class="flex flex-col opacity-0 group-hover:opacity-100 focus-within:opacity-100 transition-all shrink-0"
          >
            <button
              onclick={() => player.moveTrack(i, i - 1)}
              disabled={i === 0}
              class="p-0.5 disabled:opacity-30 disabled:cursor-not-allowed"
              style="color: var(--text-tertiary);"
              aria-label="Move up"
            >
              <ChevronUp size={12} />
            </button>
            <button
              onclick={() => player.moveTrack(i, i + 1)}
              disabled={i === player.queue.length - 1}
              class="p-0.5 disabled:opacity-30 disabled:cursor-not-allowed"
              style="color: var(--text-tertiary);"
              aria-label="Move down"
            >
              <ChevronDown size={12} />
            </button>
          </div>

          <button
            onclick={() => player.removeFromQueue(i)}
            class="opacity-0 group-hover:opacity-100 focus-visible:opacity-100 transition-all shrink-0"
            style="color: var(--text-tertiary);"
            aria-label="Remove from queue"
          >
            <X size={14} />
          </button>
        </div>
      {/each}
    </div>
  {/if}
</div>
