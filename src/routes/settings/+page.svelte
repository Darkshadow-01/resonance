<script lang="ts">
  import { onMount } from 'svelte';
  import { auth } from '$lib/stores/auth.svelte';
  import { goto } from '$app/navigation';
  import { triggerSync } from '$lib/services/sync';
  import { handleError } from '$lib/services/error';
  import { downloads } from '$lib/stores/downloads.svelte';
  import { Settings, Server, LogOut, RefreshCw, HardDrive, Trash2 } from '@lucide/svelte';

  let isSyncing = $state(false);
  let syncMessage = $state('');
  let showClearConfirm = $state(false);
  let showSignOutConfirm = $state(false);

  onMount(() => {
    downloads.refreshStorageUsage();
  });

  async function sync() {
    if (!auth.serverUrl || !auth.username || !auth.token || !auth.salt) return;
    isSyncing = true;
    syncMessage = '';
    try {
      await triggerSync();
      syncMessage = 'Sync complete';
    } catch (e: unknown) {
      const err = handleError(e);
      syncMessage = err.message || 'Sync failed';
    } finally {
      isSyncing = false;
    }
  }

  async function clearCache() {
    await downloads.clearCache();
    showClearConfirm = false;
  }

  function formatBytes(bytes: number): string {
    if (bytes === 0) return '0 B';
    const k = 1024;
    const sizes = ['B', 'KB', 'MB', 'GB'];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return parseFloat((bytes / Math.pow(k, i)).toFixed(1)) + ' ' + sizes[i];
  }
</script>

<div class="p-6 max-w-3xl mx-auto">
  <h1 class="text-2xl font-bold tracking-tight mb-8">Settings</h1>

  {#if auth.isAuthenticated}
    <!-- Server -->
    <section class="mb-8">
      <h2
        class="flex items-center gap-2 text-sm font-semibold text-zinc-400 uppercase tracking-wider mb-4"
      >
        <Server size={14} />
        Server
      </h2>
      <div class="bg-zinc-900 border border-zinc-800 rounded-xl p-4 space-y-3">
        <div class="flex justify-between items-center">
          <span class="text-sm text-zinc-400">URL</span>
          <span class="text-sm text-white font-mono">{auth.serverUrl}</span>
        </div>
        <div class="flex justify-between items-center">
          <span class="text-sm text-zinc-400">Username</span>
          <span class="text-sm text-white">{auth.username}</span>
        </div>
      </div>
    </section>

    <!-- Actions -->
    <section class="mb-8">
      <h2
        class="flex items-center gap-2 text-sm font-semibold text-zinc-400 uppercase tracking-wider mb-4"
      >
        <Settings size={14} />
        Actions
      </h2>
      <div class="space-y-2">
        <button
          onclick={sync}
          disabled={isSyncing}
          class="flex items-center gap-3 w-full bg-zinc-900 border border-zinc-800 rounded-xl p-4 text-left hover:bg-zinc-800/50 transition-colors disabled:opacity-50"
        >
          <RefreshCw size={16} class="text-zinc-400 {isSyncing ? 'animate-spin' : ''}" />
          <span class="text-sm text-white">{isSyncing ? 'Syncing...' : 'Re-sync Library'}</span>
        </button>
        <button
          onclick={() => (showSignOutConfirm = true)}
          class="flex items-center gap-3 w-full bg-zinc-900 border border-zinc-800 rounded-xl p-4 text-left hover:bg-zinc-800/50 transition-colors"
        >
          <LogOut size={16} class="text-red-400" />
          <span class="text-sm text-red-400">Sign Out</span>
        </button>
      </div>
      {#if showSignOutConfirm}
        <div class="bg-zinc-800/50 border border-zinc-700/50 rounded-lg p-4 mt-3">
          <p class="text-sm text-zinc-300 mb-4">
            Sign out and clear saved credentials? You'll need to log in again.
          </p>
          <div class="flex gap-2">
            <button
              onclick={() => auth.logout().then(() => goto('/login'))}
              class="px-4 py-2 bg-red-600 text-white text-sm font-medium rounded-lg hover:bg-red-700 transition-colors"
            >
              Sign Out
            </button>
            <button
              onclick={() => (showSignOutConfirm = false)}
              class="px-4 py-2 bg-zinc-700 text-zinc-300 text-sm rounded-lg hover:bg-zinc-600 transition-colors"
            >
              Cancel
            </button>
          </div>
        </div>
      {/if}
      {#if syncMessage}
        <div
          class="mt-3 text-sm {syncMessage === 'Sync complete' ? 'text-green-400' : 'text-red-400'}"
        >
          {syncMessage}
        </div>
      {/if}
    </section>
  {/if}

  <!-- Storage -->
  <section class="mb-8">
    <h2
      class="flex items-center gap-2 text-sm font-semibold text-zinc-400 uppercase tracking-wider mb-4"
    >
      <HardDrive size={14} />
      Storage
    </h2>
    <div class="bg-zinc-900 border border-zinc-800 rounded-xl p-5 space-y-5">
      {#if downloads.storageUsage}
        <div>
          <div class="flex justify-between items-center mb-3">
            <span class="text-sm text-zinc-300 font-medium">Downloaded Music</span>
            <span class="text-sm text-white font-mono tabular-nums"
              >{formatBytes(downloads.storageUsage.cache_size_bytes)}</span
            >
          </div>
          <div class="w-full bg-zinc-800 rounded-full h-2 overflow-hidden">
            <div
              class="bg-gradient-to-r from-blue-500 to-blue-400 h-2 rounded-full transition-all duration-500 ease-out"
              style="width: {Math.min(
                (downloads.storageUsage.cache_size_bytes / (5 * 1024 * 1024 * 1024)) * 100,
                100,
              )}%"
            ></div>
          </div>
          <div class="flex justify-between items-center mt-2">
            <p class="text-xs text-zinc-500">{downloads.storageUsage.track_count} tracks</p>
            <p class="text-xs text-zinc-600">5 GB max</p>
          </div>
        </div>
      {:else}
        <p class="text-sm text-zinc-500">Loading storage info...</p>
      {/if}
      <button
        onclick={() => (showClearConfirm = true)}
        class="flex items-center gap-3 w-full bg-zinc-800/50 border border-zinc-700/50 rounded-lg p-3 text-left hover:bg-zinc-800 transition-colors group"
      >
        <Trash2 size={16} class="text-zinc-500 group-hover:text-red-400 transition-colors" />
        <span class="text-sm text-zinc-400 group-hover:text-red-400 transition-colors"
          >Clear Cache</span
        >
      </button>
      {#if showClearConfirm}
        <div class="bg-zinc-800/50 border border-zinc-700/50 rounded-lg p-4">
          <p class="text-sm text-zinc-300 mb-4">
            Delete all downloaded music? This cannot be undone.
          </p>
          <div class="flex gap-2">
            <button
              onclick={clearCache}
              class="px-4 py-2 bg-red-600 text-white text-sm font-medium rounded-lg hover:bg-red-700 transition-colors"
            >
              Clear
            </button>
            <button
              onclick={() => (showClearConfirm = false)}
              class="px-4 py-2 bg-zinc-700 text-zinc-300 text-sm rounded-lg hover:bg-zinc-600 transition-colors"
            >
              Cancel
            </button>
          </div>
        </div>
      {/if}
    </div>
  </section>

  <!-- About -->
  <section>
    <h2 class="text-sm font-semibold text-zinc-400 uppercase tracking-wider mb-4">About</h2>
    <div class="bg-zinc-900 border border-zinc-800 rounded-xl p-4 space-y-3">
      <div class="flex justify-between items-center">
        <span class="text-sm text-zinc-400">Version</span>
        <span class="text-sm text-white">0.1.0</span>
      </div>
      <div class="flex justify-between items-center">
        <span class="text-sm text-zinc-400">Build</span>
        <span class="text-sm text-white">Desktop (Linux)</span>
      </div>
    </div>
  </section>
</div>
