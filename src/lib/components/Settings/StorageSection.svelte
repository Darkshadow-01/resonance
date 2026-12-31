<script lang="ts">
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { auth } from '$lib/stores/auth.svelte';
  import { downloads } from '$lib/stores/downloads.svelte';
  import { player } from '$lib/stores/player.svelte';
  import { clearAllServers, makeServerId } from '$lib/services/auth';
  import { clearOfflineMutations, clearPlaylistSnapshots } from '$lib/services/offline-outbox';
  import {
    wipeAllData,
    getMaxCacheSize,
    setMaxCacheSize,
    getDownloadTtl,
    setDownloadTtl,
    cleanupDownloads,
    getDownloadsDir,
    setDownloadsDir,
    resetDownloadsDir,
    type DownloadsDirInfo,
  } from '$lib/services/download';
  import { getWifiOnlyDownloads, setWifiOnlyDownloads } from '$lib/services/prefs';
  import { formatBytes } from '$lib/utils/format';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import { isDemoMode } from '$lib/services/demoMode';
  import InlineError from '$lib/components/Common/InlineError.svelte';
  import { HardDrive, Trash2 } from '@lucide/svelte';

  const BYTES_PER_GB = 1024 * 1024 * 1024;
  const TTL_MIN_DAYS = 1;
  const TTL_MAX_DAYS = 3650;

  let showClearConfirm = $state(false);
  let showWipeConfirm = $state(false);
  let isWiping = $state(false);
  let wipeError = $state('');

  let maxCacheBytes = $state(10 * BYTES_PER_GB);
  let capInput = $state('10');
  let ttlInput = $state('30');
  let wifiOnlyDownloads = $state(getWifiOnlyDownloads());
  let limitMessage = $state('');
  let limitError = $state('');
  let isCleaning = $state(false);

  let downloadsDir = $state<DownloadsDirInfo | null>(null);
  let dirInput = $state('');
  let dirMessage = $state('');
  let dirError = $state('');

  function applyDir(next: DownloadsDirInfo) {
    downloadsDir = next;
    dirInput = next.path;
  }

  function formatGb(bytes: number): string {
    const gb = bytes / BYTES_PER_GB;
    return Number.isInteger(gb) ? String(gb) : String(Math.round(gb * 100) / 100);
  }

  function cachePercent(): number {
    const used = downloads.storageUsage?.cache_size_bytes ?? 0;
    if (maxCacheBytes <= 0) return 0;
    return Math.min(Math.round((used / maxCacheBytes) * 100), 100);
  }

  function currentOutgoingServerId(): string {
    return auth.serverUrl && auth.username ? makeServerId(auth.serverUrl, auth.username) : '';
  }

  async function saveDownloadsDir() {
    dirMessage = '';
    dirError = '';
    try {
      applyDir(await setDownloadsDir(dirInput));
      dirMessage = 'New downloads will be saved there.';
    } catch (e) {
      dirError = sanitizeErrorMessage(e, 'Could not use that folder.');
    }
  }

  async function resetDownloadsDirToDefault() {
    dirMessage = '';
    dirError = '';
    try {
      applyDir(await resetDownloadsDir());
      dirMessage = 'Back to the default folder.';
    } catch (e) {
      dirError = sanitizeErrorMessage(e, 'Could not reset the folder.');
    }
  }

  async function saveCacheCap() {
    limitMessage = '';
    limitError = '';
    const gb = Number(capInput);
    if (!Number.isFinite(gb) || gb <= 0) {
      limitError = 'Enter a cache size above 0 GB.';
      return;
    }
    const bytes = Math.round(gb * BYTES_PER_GB);
    try {
      await setMaxCacheSize(bytes);
      maxCacheBytes = bytes;
      limitMessage = `Cache cap set to ${capInput} GB.`;
      await downloads.refreshStorageUsage();
    } catch (e) {
      limitError = sanitizeErrorMessage(e, 'Could not update the cache cap.');
    }
  }

  async function saveTtl() {
    limitMessage = '';
    limitError = '';
    const days = Number(ttlInput);
    if (!Number.isInteger(days) || days < TTL_MIN_DAYS || days > TTL_MAX_DAYS) {
      limitError = `Retention must be ${TTL_MIN_DAYS}–${TTL_MAX_DAYS} days.`;
      return;
    }
    try {
      await setDownloadTtl(days);
      ttlInput = String(days);
      limitMessage = `Downloads are kept for ${days} days.`;
    } catch (e) {
      limitError = sanitizeErrorMessage(e, 'Could not update the retention period.');
    }
  }

  async function cleanUpNow() {
    limitMessage = '';
    limitError = '';
    isCleaning = true;
    try {
      const removed = await cleanupDownloads();
      limitMessage =
        removed === 1 ? 'Removed 1 expired download.' : `Removed ${removed} expired downloads.`;
      await downloads.refreshStorageUsage();
    } catch (e) {
      limitError = sanitizeErrorMessage(e, 'Could not clean up downloads.');
    } finally {
      isCleaning = false;
    }
  }

  async function clearCache() {
    await downloads.clearCache();
    showClearConfirm = false;
  }

  async function wipeEverything() {
    isWiping = true;
    wipeError = '';
    const demo = isDemoMode();
    try {
      await wipeAllData();
      await clearAllServers();
      if (typeof localStorage !== 'undefined') localStorage.clear();
      player.clearQueue();
      clearPlaylistSnapshots();
      await clearOfflineMutations(currentOutgoingServerId());
      await auth.logout();
      showWipeConfirm = false;
      await goto('/login');
      if (demo) window.location.reload();
    } catch (e) {
      wipeError = sanitizeErrorMessage(e, 'Wipe failed.');
      showWipeConfirm = false;
    } finally {
      isWiping = false;
    }
  }

  onMount(() => {
    downloads.refreshStorageUsage();
    void (async () => {
      try {
        const bytes = await getMaxCacheSize();
        maxCacheBytes = bytes;
        capInput = formatGb(bytes);
      } catch (e) {
        limitError = sanitizeErrorMessage(e, 'Could not load the cache cap.');
      }
      try {
        ttlInput = String(await getDownloadTtl());
      } catch (e) {
        limitError = sanitizeErrorMessage(e, 'Could not load the retention period.');
      }
      try {
        applyDir(await getDownloadsDir());
      } catch (e) {
        dirError = sanitizeErrorMessage(e, 'Could not load the downloads folder.');
      }
    })();
  });
</script>

<section id="storage" class="mb-8 scroll-mt-24">
  <h2 class="flex items-center gap-2 eyebrow mb-4">
    <HardDrive size={14} aria-hidden="true" />
    Storage
  </h2>
  <div class="rounded-xl p-5 space-y-5 bg-[var(--color-surface-2)]">
    {#if downloads.storageUsage}
      <div>
        <div class="flex justify-between items-center mb-3">
          <span class="text-sm font-medium text-[var(--text-secondary)]">Downloaded Music</span>
          <span class="text-sm font-mono tabular-nums text-[var(--text-primary)]">
            {formatBytes(downloads.storageUsage.cache_size_bytes)}
          </span>
        </div>
        <div
          class="w-full rounded-full h-2 overflow-hidden bg-white/[0.06]"
          role="progressbar"
          aria-valuenow={cachePercent()}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-label="Storage usage"
        >
          <div
            class="h-2 rounded-full transition-[width] duration-slow ease-out bg-[var(--accent)]"
            style:width="{cachePercent()}%"
          ></div>
        </div>
        <div class="flex justify-between items-center mt-2">
          <p class="text-sm text-[var(--text-tertiary)]">
            {downloads.storageUsage.track_count} tracks
          </p>
          <p class="meta text-[var(--text-muted)]">{formatGb(maxCacheBytes)} GB max</p>
        </div>
      </div>
    {:else}
      <p class="text-sm text-[var(--text-tertiary)]">Loading cache details...</p>
    {/if}

    <div class="pt-4 border-t border-[var(--border)]">
      <label class="flex items-start gap-3 cursor-pointer">
        <input
          type="checkbox"
          checked={wifiOnlyDownloads}
          onchange={(e) => {
            const val = e.currentTarget.checked;
            wifiOnlyDownloads = val;
            setWifiOnlyDownloads(val);
          }}
          class="mt-0.5 h-4 w-4 rounded accent-[var(--accent)]"
        />
        <div>
          <span class="text-sm font-medium text-[var(--text-primary)]">
            Wi-Fi-only downloads
          </span>
          <p class="text-sm mt-1 text-[var(--text-tertiary)]">
            Keep offline downloads off cellular/metered connections. On by default; turn this off
            to allow downloads over metered data.
          </p>
        </div>
      </label>
    </div>

    <div class="pt-4 border-t border-[var(--border)]">
      <span class="text-sm font-medium text-[var(--text-primary)]">Download limits</span>
      <p class="text-sm mt-1 text-[var(--text-tertiary)]">
        Cap the offline cache and choose how long downloads are kept. Both apply immediately:
        lowering the cap evicts the oldest files, shortening the retention sweeps everything past
        it.
      </p>

      <div class="flex flex-wrap items-end gap-3 mt-3">
        <div>
          <label class="meta block mb-1" for="cache-cap-gb">Cache cap (GB)</label>
          <input
            id="cache-cap-gb"
            type="number"
            min="1"
            step="any"
            inputmode="decimal"
            value={capInput}
            oninput={(e) => (capInput = e.currentTarget.value)}
            class="w-32 rounded-lg px-3 py-2.5 text-sm bg-[var(--color-surface-3)] text-[var(--text-primary)] border border-[var(--border)]"
          />
        </div>
        <button type="button" onclick={saveCacheCap} class="btn btn-secondary">Save cap</button>

        <div>
          <label class="meta block mb-1" for="download-ttl-days">Keep for (days)</label>
          <input
            id="download-ttl-days"
            type="number"
            min={TTL_MIN_DAYS}
            max={TTL_MAX_DAYS}
            inputmode="numeric"
            value={ttlInput}
            oninput={(e) => (ttlInput = e.currentTarget.value)}
            class="w-32 rounded-lg px-3 py-2.5 text-sm bg-[var(--color-surface-3)] text-[var(--text-primary)] border border-[var(--border)]"
          />
        </div>
        <button type="button" onclick={saveTtl} class="btn btn-secondary">Save retention</button>

        <button
          type="button"
          onclick={cleanUpNow}
          disabled={isCleaning}
          class="btn btn-secondary disabled:opacity-50"
        >
          {isCleaning ? 'Cleaning…' : 'Clean up now'}
        </button>
      </div>

      {#if limitMessage}
        <p class="text-sm mt-3 text-[var(--text-secondary)]" role="status">{limitMessage}</p>
      {/if}
      {#if limitError}
        <InlineError message={limitError} class="mt-3" />
      {/if}
    </div>

    <div class="pt-4 border-t border-[var(--border)]">
      <span class="text-sm font-medium text-[var(--text-primary)]">Downloads folder</span>
      <p class="text-sm mt-1 text-[var(--text-tertiary)]">
        {#if downloadsDir && !downloadsDir.is_default}
          You chose this folder. It sits outside the app's normal data and <strong>
            no backup is made of it
          </strong> — keep your own copy of anything you want to be able to restore.
        {:else}
          The default sits inside the app's <em>cache</em> folder, which your system may clear automatically
          — an offline download kept there can disappear. Choose a folder you keep to avoid that.
        {/if}
        Changing it does not move music you already downloaded; only new downloads use the new folder.
      </p>

      <div class="flex flex-wrap items-end gap-3 mt-3">
        <div class="min-w-0 flex-1">
          <label class="meta block mb-1" for="downloads-dir">Folder</label>
          <input
            id="downloads-dir"
            type="text"
            spellcheck="false"
            autocomplete="off"
            value={dirInput}
            oninput={(e) => (dirInput = e.currentTarget.value)}
            class="w-full rounded-lg px-3 py-2.5 text-sm font-mono bg-[var(--color-surface-3)] text-[var(--text-primary)] border border-[var(--border)]"
          />
        </div>
        <button type="button" onclick={saveDownloadsDir} class="btn btn-secondary">
          Save folder
        </button>
        {#if downloadsDir && !downloadsDir.is_default}
          <button type="button" onclick={resetDownloadsDirToDefault} class="btn btn-secondary">
            Use default
          </button>
        {/if}
      </div>

      {#if dirMessage}
        <p class="text-sm mt-3 text-[var(--text-secondary)]" role="status">{dirMessage}</p>
      {/if}
      {#if dirError}
        <InlineError message={dirError} class="mt-3" />
      {/if}
    </div>

    <button
      onclick={() => (showClearConfirm = true)}
      class="flex items-center gap-3 w-full rounded-xl px-4 py-3 text-left transition-colors group bg-white/[0.03] hover:bg-white/[0.06]"
    >
      <Trash2 size={16} class="text-[var(--text-tertiary)]" aria-hidden="true" />
      <span class="text-sm text-[var(--text-secondary)]">Clear Cache</span>
    </button>

    {#if showClearConfirm}
      <div
        class="rounded-xl p-5 bg-[var(--color-surface-3)]"
        role="alertdialog"
        aria-labelledby="clear-cache-title"
        aria-describedby="clear-cache-desc"
      >
        <p id="clear-cache-title" class="sr-only">Confirm clear cache</p>
        <p id="clear-cache-desc" class="text-sm mb-4 text-[var(--text-secondary)]">
          Delete all downloaded music? This cannot be undone.
        </p>
        <div class="flex gap-2">
          <button
            onclick={clearCache}
            class="btn btn-danger px-4 py-2 text-sm font-medium rounded-full hover:scale-[1.02] active:scale-[0.98] touch-44"
          >
            Clear
          </button>
          <button
            onclick={() => (showClearConfirm = false)}
            class="btn btn-secondary px-4 py-2 text-sm rounded-full hover:scale-[1.02] active:scale-[0.98] touch-44"
          >
            Cancel
          </button>
        </div>
      </div>
    {/if}

    <button
      type="button"
      onclick={() => (showWipeConfirm = true)}
      disabled={isWiping}
      class="flex items-center gap-3 w-full rounded-xl px-4 py-3 text-left transition-colors group bg-white/[0.03] hover:bg-white/[0.06] disabled:opacity-50"
    >
      <Trash2 size={16} class="text-[var(--error-light)]" aria-hidden="true" />
      <span class="text-sm text-[var(--error-light)]">
        {isWiping ? 'Wiping…' : 'Delete All Data'}
      </span>
    </button>

    {#if showWipeConfirm}
      <div
        class="rounded-xl p-5 bg-[var(--color-surface-3)]"
        role="alertdialog"
        aria-labelledby="wipe-title"
        aria-describedby="wipe-desc wipe-limits"
      >
        <p id="wipe-title" class="sr-only">Confirm delete all data</p>
        <p id="wipe-desc" class="text-sm mb-2 text-[var(--text-secondary)]">
          Permanently delete library cache, downloads, queue, saved servers, and preferences. You
          will be signed out. There is no undo in the app.
        </p>
        <p id="wipe-limits" class="text-xs mb-4 text-[var(--text-tertiary)]">
          Not a secure erase: the database is rewritten and downloads are removed, but the app
          cannot guarantee the old data is unrecoverable from the disk, and it cannot reach anything
          you backed up or synced elsewhere.
        </p>
        <div class="flex gap-2">
          <button
            type="button"
            onclick={wipeEverything}
            disabled={isWiping}
            class="btn btn-danger px-4 py-2 text-sm font-medium rounded-full hover:scale-[1.02] active:scale-[0.98] disabled:opacity-50 touch-44"
          >
            Delete Everything
          </button>
          <button
            type="button"
            onclick={() => (showWipeConfirm = false)}
            class="btn btn-secondary px-4 py-2 text-sm rounded-full hover:scale-[1.02] active:scale-[0.98] touch-44"
          >
            Cancel
          </button>
        </div>
        {#if wipeError}
          <InlineError message={wipeError} class="mt-3" />
        {/if}
      </div>
    {/if}
  </div>
</section>
