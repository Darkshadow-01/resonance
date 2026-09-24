<script lang="ts">
  import { onMount } from 'svelte';
  import { auth } from '$lib/stores/auth.svelte';
  import { goto } from '$app/navigation';
  import { runSync } from '$lib/services/sync';
  import { downloads } from '$lib/stores/downloads.svelte';
  import { formatBytes } from '$lib/utils/format';
  import { wipeAllData } from '$lib/services/download';
  import { clearAllServers } from '$lib/services/auth';
  import {
    getRestoreQueueOnStartup,
    setRestoreQueueOnStartup,
    getScrobbleEnabled,
    setScrobbleEnabled,
    getMaxBitRate,
    setMaxBitRate,
    VALID_BITRATES,
    type MaxBitRate,
    getCrossfadeSeconds,
    setCrossfadeSeconds,
    VALID_CROSSFADE_SECONDS,
    getReplayGainMode,
    setReplayGainMode,
    VALID_REPLAYGAIN_MODES,
    type ReplayGainMode,
    getRequireHttps,
    setRequireHttps,
  } from '$lib/services/prefs';
  import { player } from '$lib/stores/player.svelte';
  import {
    Settings,
    Server,
    LogOut,
    RefreshCw,
    HardDrive,
    Trash2,
    ListMusic,
    Check,
    X,
    Shield,
  } from '@lucide/svelte';

  let isSyncing = $state(false);
  let syncMessage = $state('');
  let showClearConfirm = $state(false);
  let showSignOutConfirm = $state(false);
  let showWipeConfirm = $state(false);
  let isWiping = $state(false);
  let wipeError = $state('');
  let restoreQueue = $state(getRestoreQueueOnStartup());
  let scrobbleEnabled = $state(getScrobbleEnabled());
  let maxBitRate = $state<MaxBitRate>(getMaxBitRate());
  let crossfade = $state(getCrossfadeSeconds());
  let replayGain = $state<ReplayGainMode>(getReplayGainMode());
  let requireHttps = $state(getRequireHttps());
  let switchError = $state('');

  onMount(() => {
    downloads.refreshStorageUsage();
    void auth.refreshServers();
  });

  function isActiveServer(id: string): boolean {
    const s = auth.servers.find((x) => x.id === id);
    if (!s || !auth.serverUrl || !auth.username) return false;
    return s.serverUrl === auth.serverUrl && s.username === auth.username;
  }

  async function switchToServer(id: string) {
    switchError = '';
    try {
      const ok = await auth.switchTo(id);
      if (!ok) switchError = 'Could not switch server.';
    } catch (e) {
      switchError = e instanceof Error ? e.message : 'Could not switch server.';
    }
  }

  async function removeServer(id: string) {
    switchError = '';
    try {
      await auth.removeServer(id);
    } catch (e) {
      switchError = e instanceof Error ? e.message : 'Could not remove server.';
    }
  }

  async function sync() {
    isSyncing = true;
    syncMessage = '';
    try {
      await runSync({
        onSuccess: () => {
          syncMessage = 'Sync complete';
        },
        onError: (msg) => {
          syncMessage = msg;
        },
      });
    } finally {
      isSyncing = false;
    }
  }

  async function clearCache() {
    await downloads.clearCache();
    showClearConfirm = false;
  }

  async function wipeEverything() {
    isWiping = true;
    wipeError = '';
    try {
      await wipeAllData();
      await clearAllServers();
      if (typeof localStorage !== 'undefined') localStorage.clear();
      await auth.logout();
      showWipeConfirm = false;
      await goto('/login');
    } catch (e) {
      wipeError = e instanceof Error ? e.message : 'Wipe failed.';
      showWipeConfirm = false;
    } finally {
      isWiping = false;
    }
  }
</script>

<div class="px-8 py-6 max-w-3xl mx-auto">
  <h1 class="text-2xl font-bold tracking-tight mb-8" style="color: var(--text-primary);">
    Settings
  </h1>

  {#if auth.isAuthenticated}
    <!-- Server -->
    <section class="mb-8">
      <h2
        class="flex items-center gap-2 text-sm font-semibold uppercase tracking-widest mb-4"
        style="color: var(--text-tertiary);"
      >
        <Server size={14} />
        Server
      </h2>
      <div class="rounded-xl p-5 space-y-4" style="background: var(--color-surface-2);">
        <div class="flex justify-between items-center">
          <span class="text-sm" style="color: var(--text-tertiary);">URL</span>
          <span class="text-sm font-mono" style="color: var(--text-primary);">{auth.serverUrl}</span
          >
        </div>
        <div class="flex justify-between items-center">
          <span class="text-sm" style="color: var(--text-tertiary);">Username</span>
          <span class="text-sm" style="color: var(--text-primary);">{auth.username}</span>
        </div>
      </div>
      {#if auth.servers.length > 1}
        <div class="mt-4 space-y-2">
          <p
            class="text-xs font-semibold uppercase tracking-widest mb-2"
            style="color: var(--text-tertiary);"
          >
            Saved servers
          </p>
          {#each auth.servers as server (server.id)}
            <div
              class="flex items-center justify-between gap-3 rounded-xl px-4 py-3"
              style="background: var(--color-surface-2);"
            >
              <div class="min-w-0">
                <p class="text-sm truncate" style="color: var(--text-primary);">
                  {server.serverUrl}
                </p>
                <p class="text-xs truncate" style="color: var(--text-tertiary);">
                  {server.username}
                </p>
              </div>
              <div class="flex items-center gap-2 shrink-0">
                {#if isActiveServer(server.id)}
                  <span
                    class="inline-flex items-center gap-1 text-xs"
                    style="color: var(--success-light);"
                  >
                    <Check size={12} aria-hidden="true" />
                    Active
                  </span>
                {:else}
                  <button
                    type="button"
                    onclick={() => switchToServer(server.id)}
                    class="px-3 py-1.5 text-xs font-medium rounded-full transition-all hover:scale-[1.02]"
                    style="background: var(--accent); color: var(--color-white);"
                    aria-label={`Switch to ${server.serverUrl}`}
                  >
                    Switch
                  </button>
                {/if}
                <button
                  type="button"
                  onclick={() => removeServer(server.id)}
                  class="p-1.5 rounded-full transition-colors hover:bg-white/[0.06]"
                  style="color: var(--text-tertiary);"
                  aria-label={`Remove ${server.serverUrl}`}
                >
                  <X size={14} aria-hidden="true" />
                </button>
              </div>
            </div>
          {/each}
          {#if switchError}
            <p class="text-xs" style="color: var(--error-light);" role="alert">{switchError}</p>
          {/if}
        </div>
      {/if}
    </section>

    <!-- Actions -->
    <section class="mb-8">
      <h2
        class="flex items-center gap-2 text-sm font-semibold uppercase tracking-widest mb-4"
        style="color: var(--text-tertiary);"
      >
        <Settings size={14} />
        Actions
      </h2>
      <div class="space-y-2">
        <button
          onclick={sync}
          disabled={isSyncing}
          class="flex items-center gap-3 w-full rounded-xl px-5 py-4 text-left transition-colors disabled:opacity-50 hover:bg-[var(--color-surface-3)]"
          style="background: var(--color-surface-2);"
        >
          <RefreshCw
            size={16}
            style="color: var(--text-secondary);"
            class={isSyncing ? 'animate-spin' : ''}
          />
          <span class="text-sm font-medium" style="color: var(--text-primary);">
            {isSyncing ? 'Syncing...' : 'Re-sync Library'}
          </span>
        </button>
        <button
          onclick={() => (showSignOutConfirm = true)}
          class="flex items-center gap-3 w-full rounded-xl px-5 py-4 text-left transition-colors hover:bg-[var(--color-surface-3)]"
          style="background: var(--color-surface-2);"
        >
          <LogOut size={16} style="color: var(--error-light);" />
          <span class="text-sm font-medium" style="color: var(--error-light);">Sign Out</span>
        </button>
      </div>
      {#if showSignOutConfirm}
        <div
          class="rounded-xl p-5 mt-3"
          style="background: var(--color-surface-3);"
          role="alertdialog"
          aria-labelledby="sign-out-title"
          aria-describedby="sign-out-desc"
        >
          <p id="sign-out-title" class="sr-only">Confirm sign out</p>
          <p id="sign-out-desc" class="text-sm mb-4" style="color: var(--text-secondary);">
            Sign out and clear saved credentials? You'll need to log in again.
          </p>
          <div class="flex gap-2">
            <button
              onclick={() => auth.logout().then(() => goto('/login'))}
              class="px-4 py-2 text-sm font-medium rounded-full transition-all hover:scale-[1.02] active:scale-[0.98]"
              style="background: var(--error); color: var(--color-white);"
            >
              Sign Out
            </button>
            <button
              onclick={() => (showSignOutConfirm = false)}
              class="px-4 py-2 text-sm rounded-full transition-all hover:scale-[1.02] active:scale-[0.98]"
              style="background: rgba(255,255,255,0.06); color: var(--text-secondary);"
            >
              Cancel
            </button>
          </div>
        </div>
      {/if}
      {#if syncMessage}
        <div
          class="mt-3 text-sm"
          style="color: {syncMessage === 'Sync complete'
            ? 'var(--success-light)'
            : 'var(--error-light)'};"
          role="status"
        >
          {syncMessage}
        </div>
      {/if}
    </section>
  {/if}

  <!-- Playback -->
  <section class="mb-8">
    <h2
      class="flex items-center gap-2 text-sm font-semibold uppercase tracking-widest mb-4"
      style="color: var(--text-tertiary);"
    >
      <ListMusic size={14} />
      Playback
    </h2>
    <div class="rounded-xl p-5" style="background: var(--color-surface-2);">
      <label class="flex items-start gap-3 cursor-pointer">
        <input
          type="checkbox"
          checked={restoreQueue}
          onchange={(e) => {
            const val = (e.target as HTMLInputElement).checked;
            restoreQueue = val;
            setRestoreQueueOnStartup(val);
          }}
          class="mt-0.5 h-4 w-4 rounded"
          style="accent-color: var(--accent);"
        />
        <div>
          <span class="text-sm font-medium" style="color: var(--text-primary);">
            Restore queue on startup
          </span>
          <p class="text-xs mt-1" style="color: var(--text-tertiary);">
            When enabled, your last queue is restored when you open the app.
          </p>
        </div>
      </label>
      <label class="flex items-start gap-3 cursor-pointer mt-4">
        <input
          type="checkbox"
          checked={scrobbleEnabled}
          onchange={(e) => {
            const val = (e.target as HTMLInputElement).checked;
            scrobbleEnabled = val;
            setScrobbleEnabled(val);
          }}
          class="mt-0.5 h-4 w-4 rounded"
          style="accent-color: var(--accent);"
        />
        <div>
          <span class="text-sm font-medium" style="color: var(--text-primary);">
            Scrobble plays
          </span>
          <p class="text-xs mt-1" style="color: var(--text-tertiary);">
            Report listens to your server (Last.fm / play counts) after half the track or 4 minutes.
          </p>
        </div>
      </label>
      <label class="flex items-start gap-3 cursor-pointer mt-4">
        <div class="w-full">
          <span class="text-sm font-medium" style="color: var(--text-primary);"> Max bitrate </span>
          <p class="text-xs mt-1 mb-2" style="color: var(--text-tertiary);">
            Transcode streams above this rate. Original keeps full quality.
          </p>
          <select
            bind:value={maxBitRate}
            onchange={() => setMaxBitRate(maxBitRate)}
            class="w-full rounded-lg px-3 py-2 text-sm"
            style="background: var(--color-surface-3); color: var(--text-primary); border: 1px solid var(--border);"
            aria-label="Max bitrate"
          >
            {#each VALID_BITRATES as rate (rate)}
              <option value={rate}>{rate === 0 ? 'Original' : `${rate} kbps`}</option>
            {/each}
          </select>
        </div>
      </label>
      <div class="flex items-start gap-3 mt-4">
        <div class="w-full">
          <span class="text-sm font-medium" style="color: var(--text-primary);"> Crossfade </span>
          <p class="text-xs mt-1 mb-2" style="color: var(--text-tertiary);">
            Fade between tracks. Off skips the blend.
          </p>
          <select
            bind:value={crossfade}
            onchange={() => setCrossfadeSeconds(crossfade)}
            class="w-full rounded-lg px-3 py-2 text-sm"
            style="background: var(--color-surface-3); color: var(--text-primary); border: 1px solid var(--border);"
            aria-label="Crossfade duration"
          >
            {#each VALID_CROSSFADE_SECONDS as sec (sec)}
              <option value={sec}>{sec === 0 ? 'Off' : `${sec}s`}</option>
            {/each}
          </select>
        </div>
      </div>
      <div class="flex items-start gap-3 mt-4">
        <div class="w-full">
          <span class="text-sm font-medium" style="color: var(--text-primary);"> ReplayGain </span>
          <p class="text-xs mt-1 mb-2" style="color: var(--text-tertiary);">
            Normalize loudness using tags stored on your server.
          </p>
          <select
            bind:value={replayGain}
            onchange={() => {
              setReplayGainMode(replayGain);
              player.refreshReplayGain();
            }}
            class="w-full rounded-lg px-3 py-2 text-sm"
            style="background: var(--color-surface-3); color: var(--text-primary); border: 1px solid var(--border);"
            aria-label="ReplayGain mode"
          >
            {#each VALID_REPLAYGAIN_MODES as mode (mode)}
              <option value={mode}>{mode.charAt(0).toUpperCase() + mode.slice(1)}</option>
            {/each}
          </select>
        </div>
      </div>
    </div>
  </section>

  <!-- Storage -->
  <section class="mb-8">
    <h2
      class="flex items-center gap-2 text-sm font-semibold uppercase tracking-widest mb-4"
      style="color: var(--text-tertiary);"
    >
      <HardDrive size={14} />
      Storage
    </h2>
    <div class="rounded-xl p-5 space-y-5" style="background: var(--color-surface-2);">
      {#if downloads.storageUsage}
        <div>
          <div class="flex justify-between items-center mb-3">
            <span class="text-sm font-medium" style="color: var(--text-secondary);">
              Downloaded Music
            </span>
            <span class="text-sm font-mono tabular-nums" style="color: var(--text-primary);">
              {formatBytes(downloads.storageUsage.cache_size_bytes)}
            </span>
          </div>
          <div
            class="w-full rounded-full h-2 overflow-hidden"
            style="background: rgba(255,255,255,0.06);"
            role="progressbar"
            aria-valuenow={Math.min(
              Math.round(
                (downloads.storageUsage.cache_size_bytes / (5 * 1024 * 1024 * 1024)) * 100,
              ),
              100,
            )}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-label="Storage usage"
          >
            <div
              class="h-2 rounded-full transition-all duration-500 ease-out"
              style="background: var(--accent); width: {Math.min(
                (downloads.storageUsage.cache_size_bytes / (5 * 1024 * 1024 * 1024)) * 100,
                100,
              )}%;"
            ></div>
          </div>
          <div class="flex justify-between items-center mt-2">
            <p class="text-xs" style="color: var(--text-tertiary);">
              {downloads.storageUsage.track_count} tracks
            </p>
            <p class="text-xs" style="color: var(--text-muted);">5 GB max</p>
          </div>
        </div>
      {:else}
        <p class="text-sm" style="color: var(--text-tertiary);">Loading storage info...</p>
      {/if}
      <button
        onclick={() => (showClearConfirm = true)}
        class="flex items-center gap-3 w-full rounded-xl px-4 py-3 text-left transition-colors group hover:bg-white/[0.06]"
        style="background: rgba(255,255,255,0.03);"
      >
        <Trash2 size={16} style="color: var(--text-tertiary);" />
        <span class="text-sm" style="color: var(--text-secondary);">Clear Cache</span>
      </button>
      {#if showClearConfirm}
        <div
          class="rounded-xl p-5"
          style="background: var(--color-surface-3);"
          role="alertdialog"
          aria-labelledby="clear-cache-title"
          aria-describedby="clear-cache-desc"
        >
          <p id="clear-cache-title" class="sr-only">Confirm clear cache</p>
          <p id="clear-cache-desc" class="text-sm mb-4" style="color: var(--text-secondary);">
            Delete all downloaded music? This cannot be undone.
          </p>
          <div class="flex gap-2">
            <button
              onclick={clearCache}
              class="px-4 py-2 text-sm font-medium rounded-full transition-all hover:scale-[1.02] active:scale-[0.98]"
              style="background: var(--error); color: var(--color-white);"
            >
              Clear
            </button>
            <button
              onclick={() => (showClearConfirm = false)}
              class="px-4 py-2 text-sm rounded-full transition-all hover:scale-[1.02] active:scale-[0.98]"
              style="background: rgba(255,255,255,0.06); color: var(--text-secondary);"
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
        class="flex items-center gap-3 w-full rounded-xl px-4 py-3 text-left transition-colors group hover:bg-white/[0.06] disabled:opacity-50"
        style="background: rgba(255,255,255,0.03);"
      >
        <Trash2 size={16} style="color: var(--error-light);" />
        <span class="text-sm" style="color: var(--error-light);">
          {isWiping ? 'Wiping…' : 'Delete All Data'}
        </span>
      </button>
      {#if showWipeConfirm}
        <div
          class="rounded-xl p-5"
          style="background: var(--color-surface-3);"
          role="alertdialog"
          aria-labelledby="wipe-title"
          aria-describedby="wipe-desc"
        >
          <p id="wipe-title" class="sr-only">Confirm delete all data</p>
          <p id="wipe-desc" class="text-sm mb-4" style="color: var(--text-secondary);">
            Permanently delete library cache, downloads, queue, saved servers, and preferences. This
            cannot be undone. You will be signed out.
          </p>
          <div class="flex gap-2">
            <button
              type="button"
              onclick={wipeEverything}
              disabled={isWiping}
              class="px-4 py-2 text-sm font-medium rounded-full transition-all hover:scale-[1.02] active:scale-[0.98] disabled:opacity-50"
              style="background: var(--error); color: var(--color-white);"
            >
              Delete Everything
            </button>
            <button
              type="button"
              onclick={() => (showWipeConfirm = false)}
              class="px-4 py-2 text-sm rounded-full transition-all hover:scale-[1.02] active:scale-[0.98]"
              style="background: rgba(255,255,255,0.06); color: var(--text-secondary);"
            >
              Cancel
            </button>
          </div>
          {#if wipeError}
            <p class="text-xs mt-3" style="color: var(--error-light);" role="alert">{wipeError}</p>
          {/if}
        </div>
      {/if}
    </div>
  </section>

  <!-- Security -->
  <section class="mb-8">
    <h2
      class="flex items-center gap-2 text-sm font-semibold uppercase tracking-widest mb-4"
      style="color: var(--text-tertiary);"
    >
      <Shield size={14} />
      Security
    </h2>
    <div class="rounded-xl p-5" style="background: var(--color-surface-2);">
      <label class="flex items-start gap-3 cursor-pointer">
        <input
          type="checkbox"
          checked={requireHttps}
          onchange={(e) => {
            const val = (e.target as HTMLInputElement).checked;
            requireHttps = val;
            setRequireHttps(val);
          }}
          class="mt-0.5 h-4 w-4 rounded"
          style="accent-color: var(--accent);"
        />
        <div>
          <span class="text-sm font-medium" style="color: var(--text-primary);">
            Require HTTPS
          </span>
          <p class="text-xs mt-1" style="color: var(--text-tertiary);">
            Block cleartext HTTP logins entirely. Recommended for public networks.
          </p>
        </div>
      </label>
    </div>
  </section>

  <!-- About -->
  <section>
    <h2
      class="text-sm font-semibold uppercase tracking-widest mb-4"
      style="color: var(--text-tertiary);"
    >
      About
    </h2>
    <div class="rounded-xl p-5 space-y-4" style="background: var(--color-surface-2);">
      <div class="flex justify-between items-center">
        <span class="text-sm" style="color: var(--text-tertiary);">Version</span>
        <span class="text-sm" style="color: var(--text-primary);">0.1.0</span>
      </div>
      <div class="flex justify-between items-center">
        <span class="text-sm" style="color: var(--text-tertiary);">Build</span>
        <span class="text-sm" style="color: var(--text-primary);">Desktop (Linux)</span>
      </div>
    </div>
  </section>
</div>
