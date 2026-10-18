<script lang="ts">
  /**
   * The queue's controls (clear + count), shared by the page title bar and the
   * sheet header. Not a presentation in itself — the two chromes place it
   * differently (right of a page h1, or right of the sheet's "Up Next").
   */
  import { player } from '$lib/stores/player.svelte';
  import { Trash2 } from '@lucide/svelte';
</script>

<div class="flex items-center gap-3">
  {#if player.queue.length > 0}
    <!-- Real 44px box rather than a touch halo: in the sheet this is the first
         row of a scroll container, so a halo would be clipped at the top and
         the effective target would never reach 44px. -->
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
