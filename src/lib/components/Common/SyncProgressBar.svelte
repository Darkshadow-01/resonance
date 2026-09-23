<script lang="ts">
  import { syncProgress } from '$lib/stores/sync-progress.svelte';
</script>

{#if syncProgress.isSyncing || syncProgress.error}
  <div
    class="fixed top-0 left-0 right-0 z-40 glass"
    style="background: rgba(10, 10, 10, 0.9); border-bottom: 1px solid var(--border);"
  >
    <div class="max-w-7xl mx-auto px-4 py-2">
      {#if syncProgress.isSyncing}
        <div class="flex items-center gap-3">
          <div
            class="animate-spin rounded-full h-4 w-4 border-2 border-t-transparent"
            style="border-color: var(--accent); border-top-color: transparent;"
          ></div>
          <div class="flex-1">
            <div class="flex justify-between text-sm mb-1">
              <span style="color: var(--text-secondary);">Syncing library...</span>
              <span style="color: var(--text-tertiary);">
                {syncProgress.albumsProcessed} of {syncProgress.albumsTotal} albums
              </span>
            </div>
            <div
              class="w-full rounded-full h-2"
              style="background: var(--bg-elevated);"
              role="progressbar"
              aria-valuenow={syncProgress.percent}
              aria-valuemin={0}
              aria-valuemax={100}
              aria-label="Sync progress"
            >
              <div
                class="h-2 rounded-full transition-all duration-300"
                style="background: var(--accent); width: {syncProgress.percent}%;"
              ></div>
            </div>
          </div>
        </div>
      {:else if syncProgress.error}
        <div class="flex items-center gap-3" style="color: var(--error-light);" role="alert">
          <span>⚠</span>
          <span class="flex-1">Sync failed: {syncProgress.error}</span>
          <button
            onclick={() => syncProgress.failSync('')}
            class="text-sm"
            style="color: var(--error-light);"
          >
            Dismiss
          </button>
        </div>
      {/if}
    </div>
  </div>
{/if}
