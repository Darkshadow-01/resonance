<script lang="ts">
  import { syncProgress } from '$lib/stores/sync-progress.svelte';
  import { listen } from '@tauri-apps/api/event';
  import { onMount } from 'svelte';

  interface SyncProgressEvent {
    albums_processed?: number;
    albums_total?: number;
    percent?: number;
    message?: string;
  }

  onMount(() => {
    const unlisten = listen<SyncProgressEvent>('sync-progress', (event) => {
      const data = event.payload;
      if (data.albums_total !== undefined && data.albums_total > 0 && !syncProgress.isSyncing) {
        syncProgress.startSync(data.albums_total);
      }
      if (data.albums_processed !== undefined) {
        syncProgress.updateProgress(data.albums_processed);
      }
    });

    return () => {
      unlisten.then((fn) => fn());
    };
  });
</script>

{#if syncProgress.isSyncing || syncProgress.error}
  <div class="fixed top-0 left-0 right-0 z-40 bg-zinc-900 border-b border-zinc-800">
    <div class="max-w-7xl mx-auto px-4 py-2">
      {#if syncProgress.isSyncing}
        <div class="flex items-center gap-3">
          <div
            class="animate-spin rounded-full h-4 w-4 border-2 border-blue-500 border-t-transparent"
          ></div>
          <div class="flex-1">
            <div class="flex justify-between text-sm mb-1">
              <span class="text-zinc-300">Syncing library...</span>
              <span class="text-zinc-400">
                {syncProgress.albumsProcessed} of {syncProgress.albumsTotal} albums
              </span>
            </div>
            <div class="w-full bg-zinc-800 rounded-full h-2">
              <div
                class="bg-blue-500 h-2 rounded-full transition-all duration-300"
                style="width: {syncProgress.percent}%"
              ></div>
            </div>
          </div>
        </div>
      {:else if syncProgress.error}
        <div class="flex items-center gap-3 text-red-400">
          <span>{'\u26A0'}</span>
          <span class="flex-1">Sync failed: {syncProgress.error}</span>
          <button
            onclick={() => syncProgress.failSync('')}
            class="text-sm hover:text-red-300"
          >
            Dismiss
          </button>
        </div>
      {/if}
    </div>
  </div>
{/if}
