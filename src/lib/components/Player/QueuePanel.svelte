<script lang="ts">
  import { player } from '$lib/stores/player.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import { formatDuration } from '$lib/utils/format';
  import { X, Music, ChevronUp, ChevronDown, Trash2 } from '@lucide/svelte';

  function removeFromQueue(index: number) {
    player.removeFromQueue(index);
  }

  function moveUp(index: number) {
    player.moveTrack(index, index - 1);
  }

  function moveDown(index: number) {
    player.moveTrack(index, index + 1);
  }
</script>

<div class="w-full max-w-md mx-auto h-full flex flex-col">
  <div class="flex items-center justify-between mb-4">
    <h3 class="text-lg font-bold" style="color: var(--text-primary);">Up Next</h3>
    <div class="flex items-center gap-3">
      {#if player.queue.length > 0}
        <button
          onclick={() => player.clearQueue()}
          class="text-xs transition-colors"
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
    <div class="flex-1 overflow-y-auto space-y-0.5 min-h-0">
      {#each player.queue as track, i (track.id + '-' + i)}
        {@const isCurrent = player.currentTrack?.id === track.id}
        {@const trackCover = getCoverArtUrl(auth, track.cover_art, '60')}
        <div
          class="flex items-center gap-3 p-2 rounded-lg transition-colors group"
          role="listitem"
          style={isCurrent ? 'background: var(--track-row-bg-active);' : 'background: transparent;'}
          onmouseenter={(e) => {
            if (!isCurrent) e.currentTarget.style.background = 'var(--track-row-bg-hover)';
          }}
          onmouseleave={(e) => {
            if (!isCurrent) e.currentTarget.style.background = 'transparent';
          }}
        >
          <div class="w-6 text-center">
            {#if isCurrent && player.isPlaying}
              <div class="flex items-center justify-center gap-0.5">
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
              <span class="text-xs" style="color: var(--text-muted);">{i + 1}</span>
            {/if}
          </div>

          <div
            class="w-9 h-9 rounded-lg overflow-hidden shrink-0 flex items-center justify-center"
            style="background: var(--bg-elevated);"
          >
            {#if trackCover}
              <img src={trackCover} alt="" class="w-full h-full object-cover" loading="lazy" />
            {:else}
              <Music size={12} style="color: var(--text-muted);" />
            {/if}
          </div>

          <button
            onclick={() => player.playQueuedTrack(track, player.queue)}
            class="flex-1 min-w-0 text-left"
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

          <span class="text-xs tabular-nums shrink-0" style="color: var(--text-muted);">
            {formatDuration(track.duration)}
          </span>

          <!-- Reorder controls -->
          <div class="flex flex-col opacity-0 group-hover:opacity-100 transition-all shrink-0">
            <button
              onclick={() => moveUp(i)}
              disabled={i === 0}
              class="p-0.5 disabled:opacity-30 disabled:cursor-not-allowed"
              style="color: var(--text-tertiary);"
              aria-label="Move up"
            >
              <ChevronUp size={12} />
            </button>
            <button
              onclick={() => moveDown(i)}
              disabled={i === player.queue.length - 1}
              class="p-0.5 disabled:opacity-30 disabled:cursor-not-allowed"
              style="color: var(--text-tertiary);"
              aria-label="Move down"
            >
              <ChevronDown size={12} />
            </button>
          </div>

          <button
            onclick={() => removeFromQueue(i)}
            class="opacity-0 group-hover:opacity-100 transition-all shrink-0"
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
