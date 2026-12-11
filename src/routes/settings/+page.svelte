<script lang="ts">
  import { onMount } from 'svelte';
  import { auth } from '$lib/stores/auth.svelte';
  import { goto } from '$app/navigation';
  import { runSync, runFullSync } from '$lib/services/sync';
  import { downloads } from '$lib/stores/downloads.svelte';
  import { formatBytes } from '$lib/utils/format';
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
  import { clearAllServers, makeServerId, setInsecureAck } from '$lib/services/auth';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  // Ticket 38 — kept in its own module (not folded into `sync`) so this page's
  // callers can mock the folder commands without mocking sync with them.
  import { getMusicFolders, setMusicFolder, type MusicFolder } from '$lib/services/music-folders';
  import { toast } from '$lib/stores/toast.svelte';
  import CommandPalette from '$lib/components/CommandPalette/CommandPalette.svelte';
  import InlineError from '$lib/components/Common/InlineError.svelte';
  import { getPlatformDisplayLabel } from '$lib/navigation/platform';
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
    getVinylMode,
    setVinylMode,
    VALID_VINYL_MODES,
    type VinylMode,
    getVinylMotion,
    setVinylMotion,
    VALID_VINYL_MOTIONS,
    type VinylMotion,
    getAccentId,
    type AccentId,
    getReduceTransparency,
    setReduceTransparency,
    applyTransparencyPreference,
    getLrclibEnabled,
    setLrclibEnabled,
    getDefaultSleepMinutes,
    setDefaultSleepMinutes,
    VALID_SLEEP_MINUTES,
    type SleepMinutes,
    getAutoBitrateEnabled,
    setAutoBitrateEnabled,
    getAutoplayEnabled,
    setAutoplayEnabled,
  } from '$lib/services/prefs';
  import { ACCENT_PRESETS, setAccentPreference } from '$lib/services/accent';
  import { acoustic, EQ_PRESETS, type EqPresetId } from '$lib/stores/acoustic.svelte';
  import { player } from '$lib/stores/player.svelte';
  import {
    clearOfflineMutations,
    clearPlaylistSnapshots,
    flushOfflineMutations,
  } from '$lib/services/offline-outbox';
  import { capabilities } from '$lib/stores/capabilities.svelte';
  import { updater } from '$lib/stores/updater.svelte';
  import { APP_VERSION } from '$lib/services/metrics';
  import {
    Settings,
    Server,
    LogOut,
    RefreshCw,
    Database,
    HardDrive,
    Trash2,
    ListMusic,
    Check,
    X,
    Shield,
    FolderOpen,
    Radio,
  } from '@lucide/svelte';
  import {
    formatBufferBounds,
    formatHostLabel,
    probeDeviceAudioCapabilities,
    type DeviceAudioCapabilities,
  } from '$lib/services/audioQuality';

  let isSyncing = $state(false);
  let syncMessage = $state('');
  let showClearConfirm = $state(false);
  let showSignOutConfirm = $state(false);
  let showWipeConfirm = $state(false);
  let isWiping = $state(false);
  let wipeError = $state('');
  let restoreQueue = $state(getRestoreQueueOnStartup());
  let scrobbleEnabled = $state(getScrobbleEnabled());
  let vinylMode = $state<VinylMode>(getVinylMode());
  let vinylMotion = $state<VinylMotion>(getVinylMotion());
  let accent = $state<AccentId>(getAccentId());
  let reduceTransparency = $state(getReduceTransparency());
  let maxBitRate = $state<MaxBitRate>(getMaxBitRate());
  let crossfade = $state(getCrossfadeSeconds());
  let replayGain = $state<ReplayGainMode>(getReplayGainMode());
  let lrclibEnabled = $state(getLrclibEnabled());
  let defaultSleepMinutes = $state<SleepMinutes>(getDefaultSleepMinutes());
  let autoBitrateEnabled = $state(getAutoBitrateEnabled());
  let autoplayEnabled = $state(getAutoplayEnabled());
  let requireHttps = $state(getRequireHttps());
  let switchError = $state('');
  let ackError = $state('');
  let ackRevoked = $state(false);
  let deviceAudio = $state<DeviceAudioCapabilities | null>(null);

  // --- Ticket 38: music folder picker (multi-library servers only) ---
  let musicFolders = $state<MusicFolder[]>([]);
  let selectedFolderId = $state<number | null>(null);
  let isChangingFolder = $state(false);
  let folderError = $state('');
  /** Bumped only when a write fails — see the `{#key}` around the select. */
  let folderAttempt = $state(0);

  // --- Offline downloads (ticket 15): configurable cap + TTL, manual sweep. ---
  const BYTES_PER_GB = 1024 * 1024 * 1024;
  /** Backend bounds: cap > 0 bytes, TTL in 1..=3650 days (commands/download.rs). */
  const TTL_MIN_DAYS = 1;
  const TTL_MAX_DAYS = 3650;
  let maxCacheBytes = $state(5 * BYTES_PER_GB);
  let capInput = $state('5');
  let ttlInput = $state('30');
  let limitMessage = $state('');
  let limitError = $state('');
  let isCleaning = $state(false);

  // --- Downloads folder (review: the default is a cache path) --------------
  // The default is `app_cache_dir()/downloads`; a cache directory is one the OS
  // or a cleaner may remove, so an offline download kept there can vanish. The
  // override fixes that, and the copy names the two things it cannot do: move
  // files already downloaded, or back anything up.
  let downloadsDir = $state<DownloadsDirInfo | null>(null);
  let dirInput = $state('');
  let dirMessage = $state('');
  let dirError = $state('');

  function applyDir(next: DownloadsDirInfo) {
    downloadsDir = next;
    dirInput = next.path;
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

  /** Storage-bar fill against the *configured* cap (not a hardcoded 5 GB). */
  function cachePercent(): number {
    const used = downloads.storageUsage?.cache_size_bytes ?? 0;
    if (maxCacheBytes <= 0) return 0;
    return Math.min(Math.round((used / maxCacheBytes) * 100), 100);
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

  $effect(() => {
    const kind = player.controllerKind ?? 'html';
    const engineDevice = acoustic.deviceInfo;
    let active = true;
    void probeDeviceAudioCapabilities({
      controllerKind: kind,
      engineDevice,
    })
      .then((c) => {
        if (active) deviceAudio = c;
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  });

  $effect(() => {
    if (player.controllerKind === 'engine') {
      void acoustic.loadOutputDevices();
    }
  });

  async function selectOutputDevice(deviceId: string | null) {
    const prevName = acoustic.deviceInfo?.name ?? 'previous output device';
    const updated = await acoustic.setOutputDevice(deviceId);
    if (!updated) {
      toast.showToast({
        type: 'error',
        title: 'Output switch failed',
        message: acoustic.outputError || `Could not switch output device; kept ${prevName}.`,
      });
    }
  }

  function formatOptionBuffer(minFrames: number | null, maxFrames: number | null): string {
    return formatBufferBounds(minFrames, maxFrames) ?? 'OS default buffer';
  }

  onMount(() => {
    downloads.refreshStorageUsage();
    void auth.refreshServers();
    void acoustic.load();
    // The bar and the inputs below reflect what the backend has stored; a
    // failed read keeps the 5 GB/30 day defaults rather than blank fields.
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

  /** Whole GB when exact (5368709120 → "5"), otherwise up to 2 decimals. */
  function formatGb(bytes: number): string {
    const gb = bytes / BYTES_PER_GB;
    return Number.isInteger(gb) ? String(gb) : String(Math.round(gb * 100) / 100);
  }

  function isActiveServer(id: string): boolean {
    const s = auth.servers.find((x) => x.id === id);
    if (!s || !auth.serverUrl || !auth.username) return false;
    return s.serverUrl === auth.serverUrl && s.username === auth.username;
  }

  /** Server id of the CURRENT session — capture BEFORE switch/logout/remove. */
  function currentOutgoingServerId(): string {
    return auth.serverUrl && auth.username ? makeServerId(auth.serverUrl, auth.username) : '';
  }

  /**
   * Withdraw the cleartext-HTTP acknowledgement granted for the active server:
   * the next login to it asks again (the persistent indicator stays while the
   * connection is still http://). Credentials are untouched — revoking is not
   * a sign-out. On a keychain failure nothing changes and the error shows.
   */
  async function revokeHttpAck() {
    ackError = '';
    ackRevoked = false;
    try {
      await setInsecureAck(currentOutgoingServerId(), false);
      auth.allowInsecure = false;
      ackRevoked = true;
    } catch (e) {
      ackError = sanitizeErrorMessage(e, 'Could not revoke the HTTP acknowledgement.');
    }
  }

  async function switchToServer(id: string) {
    switchError = '';
    const outgoing = currentOutgoingServerId();
    try {
      const ok = await auth.switchTo(id);
      if (ok) {
        // Queue track IDs, snapshots, and queued mutations belong to the
        // previous server; the new server's own outbox flushes next.
        player.clearQueue();
        clearPlaylistSnapshots();
        await clearOfflineMutations(outgoing);
        void flushOfflineMutations();
      } else {
        switchError = 'Could not switch server.';
      }
    } catch (e) {
      switchError = sanitizeErrorMessage(e, 'Could not switch server.');
    }
  }

  async function removeServer(id: string) {
    switchError = '';
    const wasActive = isActiveServer(id);
    const outgoing = wasActive ? currentOutgoingServerId() : '';
    try {
      await auth.removeServer(id);
      if (wasActive) {
        // Active server gone: queued mutations would target a dead config.
        player.clearQueue();
        clearPlaylistSnapshots();
        await clearOfflineMutations(outgoing);
      }
    } catch (e) {
      switchError = sanitizeErrorMessage(e, 'Could not remove server.');
    }
  }

  /** Primary action: the incremental sync every page's "Sync" button runs. */
  async function sync() {
    await runLibrarySync(runSync);
  }

  /** Secondary action: rebuild the whole local library (slow). */
  async function fullResync() {
    await runLibrarySync(runFullSync);
  }

  /**
   * Shared body for both actions — they differ only in which command runs.
   * A cancelled run fires neither callback, so `syncMessage` stays empty and
   * the page reports nothing (the stop was the user's own doing).
   */
  async function runLibrarySync(action: typeof runSync) {
    isSyncing = true;
    syncMessage = '';
    try {
      await action({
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

  // --- Ticket 38: music folder picker ---

  /**
   * Ticket 38 — fetch the libraries once the session is actually known.
   *
   * `onMount` is too early: this page mounts before the layout's async
   * `auth.init()` resolves (a cold load of /settings therefore saw
   * `isAuthenticated === false` and never fetched, so the picker could not
   * appear at all). The effect re-runs on init, on sign-in, and when the
   * active server changes — which is exactly when the folder list can differ.
   */
  $effect(() => {
    const server = auth.isAuthenticated ? auth.serverUrl : null;
    if (server) {
      void loadMusicFolders();
    } else {
      musicFolders = [];
      selectedFolderId = null;
      folderError = '';
    }
  });

  /**
   * Read the active server's libraries. A failure here is the single-library
   * case (no multi-library support) or an unmodelled command, not a user
   * error — the picker is absent in both, so nothing is shown.
   */
  async function loadMusicFolders() {
    try {
      const res = await getMusicFolders();
      musicFolders = res.folders;
      selectedFolderId = res.selectedId;
    } catch (e: unknown) {
      musicFolders = [];
      selectedFolderId = null;
      console.error('Could not load music folders:', sanitizeErrorMessage(e));
    }
  }

  /**
   * Persist the selection. The backend invalidates `last_sync_ts` (and the
   * cached discover picks) in the same command, so the resync below rebuilds
   * the local library under the new scope rather than leaving it stale.
   */
  async function changeFolder(event: Event & { currentTarget: { value: string } }) {
    const raw = event.currentTarget.value;
    // `''` is the "All libraries" option → `null` (the command's documented
    // "clear the folder id" value); anything else must be a real folder id.
    const id = raw === '' ? null : Number(raw);
    if ((id !== null && !Number.isInteger(id)) || id === selectedFolderId || isChangingFolder) {
      return;
    }
    isChangingFolder = true;
    folderError = '';
    try {
      await setMusicFolder(id);
      selectedFolderId = id;
      toast.showToast({
        type: 'info',
        title: 'Library folder changed — resyncing',
        message: 'Rebuilding the local library for the selected folder.',
      });
      // Same helper the Actions section uses, so "Syncing…"/"Sync complete"
      // reflects this run too instead of leaving the section stale.
      void runLibrarySync(runFullSync);
    } catch (e: unknown) {
      folderError = sanitizeErrorMessage(e, 'Could not change the library folder.');
      // The user's pick is already in the DOM but was never adopted — bump
      // the `{#key}` so the select is rebuilt from `selectedFolderId` and
      // the control cannot keep showing a folder the app did not take.
      folderAttempt += 1;
    } finally {
      isChangingFolder = false;
    }
  }

  async function wipeEverything() {
    isWiping = true;
    wipeError = '';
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
    } catch (e) {
      wipeError = sanitizeErrorMessage(e, 'Wipe failed.');
      showWipeConfirm = false;
    } finally {
      isWiping = false;
    }
  }
</script>

<div class="px-8 py-6 max-w-3xl mx-auto">
  <h1 class="heading heading-1 heading-serif mb-8">Settings</h1>

  {#if auth.isAuthenticated}
    <!-- Server -->
    <section class="mb-8">
      <h2 class="flex items-center gap-2 eyebrow mb-4">
        <Server size={14} />
        Server
      </h2>
      <div class="rounded-xl p-5 space-y-4" style="background: var(--color-surface-2);">
        <div class="flex justify-between items-center">
          <span class="text-sm" style="color: var(--text-tertiary);">URL</span>
          <span class="text-sm font-mono" style="color: var(--text-primary);">
            {auth.serverUrl}
          </span>
        </div>
        <div class="flex justify-between items-center">
          <span class="text-sm" style="color: var(--text-tertiary);">Username</span>
          <span class="text-sm" style="color: var(--text-primary);">{auth.username}</span>
        </div>
      </div>
      {#if auth.keychainWarning}
        <!-- Persistent (not timed): shown while saved servers are unreadable. -->
        <div
          class="mt-4 p-3 rounded-lg text-sm"
          style="background: var(--warning-muted); border: var(--border-w) solid var(--warning); color: var(--warning-light);"
          role="alert"
        >
          {auth.keychainWarning}
        </div>
      {/if}
      {#if auth.servers.length > 1}
        <div class="mt-4 space-y-2">
          <p class="eyebrow mb-2" style="color: var(--text-tertiary);">Saved servers</p>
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
                    class="inline-flex items-center gap-1 text-sm"
                    style="color: var(--success-light);"
                  >
                    <Check size={12} aria-hidden="true" />
                    Active
                  </span>
                {:else}
                  <button
                    type="button"
                    onclick={() => switchToServer(server.id)}
                    class="px-3 py-1.5 text-sm font-medium rounded-full hover:scale-[1.02] btn btn-primary min-h-11"
                    aria-label={`Switch to ${server.serverUrl}`}
                  >
                    Switch
                  </button>
                {/if}
                <button
                  type="button"
                  onclick={() => removeServer(server.id)}
                  class="p-1.5 rounded-full transition-colors hover:bg-white/[0.06] min-h-11 min-w-11 inline-flex items-center justify-center"
                  style="color: var(--text-tertiary);"
                  aria-label={`Remove ${server.serverUrl}`}
                >
                  <X size={14} aria-hidden="true" />
                </button>
              </div>
            </div>
          {/each}
          {#if switchError}
            <InlineError message={switchError} />
          {/if}
        </div>
      {/if}
    </section>

    <!-- Actions -->
    <section class="mb-8">
      <h2 class="flex items-center gap-2 eyebrow mb-4">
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
            {isSyncing ? 'Syncing...' : 'Sync Library'}
          </span>
        </button>
        <button
          onclick={fullResync}
          disabled={isSyncing}
          class="flex items-center gap-3 w-full rounded-xl px-5 py-4 text-left transition-colors disabled:opacity-50 hover:bg-[var(--color-surface-3)]"
          style="background: var(--color-surface-2);"
        >
          <Database size={16} style="color: var(--text-secondary);" />
          <span class="text-sm font-medium" style="color: var(--text-primary);">Full Resync</span>
        </button>
        <p class="text-xs" style="color: var(--text-tertiary);">
          Sync picks up what changed since the last run. Full Resync re-reads every album and track
          — much slower, use it when the library looks stale.
        </p>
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
              onclick={async () => {
                const outgoing = currentOutgoingServerId();
                player.clearQueue();
                clearPlaylistSnapshots();
                await clearOfflineMutations(outgoing);
                await auth.logout();
                void goto('/login');
              }}
              class="btn btn-danger px-4 py-2 text-sm font-medium rounded-full hover:scale-[1.02] active:scale-[0.98] touch-44"
            >
              Sign Out
            </button>
            <button
              onclick={() => (showSignOutConfirm = false)}
              class="btn btn-secondary px-4 py-2 text-sm rounded-full hover:scale-[1.02] active:scale-[0.98] touch-44"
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

    <!-- Library (ticket 38) — rendered only for a multi-library server, so a
         single-library server shows no dead control. -->
    {#if musicFolders.length > 1}
      <section class="mb-8">
        <h2 class="flex items-center gap-2 eyebrow mb-4">
          <FolderOpen size={14} />
          Library
        </h2>
        <div class="rounded-xl p-5 space-y-3" style="background: var(--color-surface-2);">
          <!-- `{#key}` on a failure counter: a native select keeps whatever the
               user last picked, and a `selected=` patch would not fire while
               `selectedFolderId` is unchanged — so a rejected write would leave
               the control advertising a folder the app never adopted. -->
          {#key folderAttempt}
            <select
              onchange={changeFolder}
              disabled={isChangingFolder}
              aria-label="Music folder"
              class="w-full rounded-lg px-3 py-3 text-sm"
              style="background: var(--color-surface-3); color: var(--text-primary); border: var(--border-w) solid var(--border);"
            >
              <option value="" selected={selectedFolderId === null}>All libraries</option>
              {#each musicFolders as folder (folder.id)}
                <option value={String(folder.id)} selected={selectedFolderId === folder.id}>
                  {folder.name}
                </option>
              {/each}
            </select>
          {/key}
          <p class="text-xs" style="color: var(--text-tertiary);">
            Sync and browse are scoped to the selected folder. Changing it rebuilds the local
            library.
          </p>
          {#if folderError}
            <InlineError message={folderError} />
          {/if}
        </div>
      </section>
    {/if}
  {/if}

  <!-- Playback -->
  <section class="mb-8">
    <h2 class="flex items-center gap-2 eyebrow mb-4">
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
          <p class="text-sm mt-1" style="color: var(--text-tertiary);">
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
          <p class="text-sm mt-1" style="color: var(--text-tertiary);">
            Report listens to your server (Last.fm / play counts) after half the track or 4 minutes.
          </p>
        </div>
      </label>
      <!-- Vinyl mode (ticket 42) — brief §7 wants the record disable-*or*
           simplified-able, so this is a three-way mode, not a checkbox.
           Same `<select>` vocabulary the other modes on this page use. -->
      <label class="flex items-start gap-3 cursor-pointer mt-4">
        <div class="w-full">
          <span class="text-sm font-medium" style="color: var(--text-primary);"> Vinyl mode </span>
          <p class="text-sm mt-1 mb-2" style="color: var(--text-tertiary);">
            The full player shows a record beside the sleeve. Full turns while you listen,
            Simplified holds still, Off shows plain artwork.
          </p>
          <select
            bind:value={vinylMode}
            onchange={() => setVinylMode(vinylMode)}
            class="w-full rounded-lg px-3 py-3 text-sm"
            style="background: var(--color-surface-3); color: var(--text-primary); border: var(--border-w) solid var(--border);"
            aria-label="Vinyl mode"
          >
            {#each VALID_VINYL_MODES as mode (mode)}
              <option value={mode}>
                {mode === 'full' ? 'Full' : mode === 'simplified' ? 'Simplified' : 'Off'}
              </option>
            {/each}
          </select>
        </div>
      </label>
      <!-- Record motion (DESIGN.md §9.2) — the named rotation vocabulary. Only
           `Full` spins, so this is inert in the other two modes; it is kept
           visible rather than hidden so the three speeds are discoverable
           (a control that vanishes with another control is worse than one that
           does nothing yet, and the label says which mode it applies to). -->
      <label class="flex items-start gap-3 cursor-pointer mt-4">
        <div class="w-full">
          <span class="text-sm font-medium" style="color: var(--text-primary);">
            Record motion
          </span>
          <p class="text-sm mt-1 mb-2" style="color: var(--text-tertiary);">
            How the record turns in Full vinyl mode. Slow is a 33, Fast a 78, Wobble is off-centre —
            the warped-record read.
          </p>
          <select
            bind:value={vinylMotion}
            onchange={() => setVinylMotion(vinylMotion)}
            class="w-full rounded-lg px-3 py-3 text-sm"
            style="background: var(--color-surface-3); color: var(--text-primary); border: var(--border-w) solid var(--border);"
            aria-label="Record motion"
          >
            {#each VALID_VINYL_MOTIONS as motion (motion)}
              <option value={motion}>
                {motion === 'slow' ? 'Slow (33⅓)' : motion === 'fast' ? 'Fast (78)' : 'Wobble'}
              </option>
            {/each}
          </select>
        </div>
      </label>
      <!-- Accent (DESIGN.md §9.1) — the three the canon names, as a real radio
           group: arrow keys move between swatches because the inputs are
           native radios, not divs with click handlers. The family (tints, halo,
           glow, and the ink on the accent fill) is *derived* from the chosen
           base in accent.ts — this control picks one colour and nothing else. -->
      <fieldset class="mt-4">
        <legend class="text-sm font-medium" style="color: var(--text-primary);"> Accent </legend>
        <p class="text-sm mt-1 mb-2" style="color: var(--text-tertiary);">
          The room's glow: active tabs, the playing row, the primary button. Contrast is checked for
          every option, so none of them is unreadable.
        </p>
        <div class="flex flex-wrap gap-2">
          {#each ACCENT_PRESETS as preset (preset.id)}
            <label
              class="flex items-center gap-2 rounded-lg px-3 py-2 cursor-pointer transition-colors"
              style="background: {accent === preset.id
                ? 'var(--accent-tint)'
                : 'var(--color-surface-3)'}; border: var(--border-w) solid {accent === preset.id
                ? 'var(--accent-tint-border)'
                : 'var(--border)'};"
              title={preset.blurb}
            >
              <input
                type="radio"
                name="accent"
                value={preset.id}
                checked={accent === preset.id}
                onchange={() => {
                  accent = preset.id;
                  setAccentPreference(preset.id);
                }}
                class="h-4 w-4"
                style="accent-color: {preset.base};"
              />
              <span
                aria-hidden="true"
                class="inline-block h-3 w-3 rounded-full"
                style="background: {preset.base};"
              ></span>
              <span class="text-sm" style="color: var(--text-primary);">{preset.label}</span>
            </label>
          {/each}
        </div>
      </fieldset>
      <!-- Glass tier opt-out (ADR-0008) — the treatment ships ON; this is the
           switch off. `applyTransparencyPreference` flips `<html
           data-transparency>` so the stylesheet decides, never the component. -->
      <label class="flex items-start gap-3 cursor-pointer mt-4">
        <input
          type="checkbox"
          checked={reduceTransparency}
          onchange={(e) => {
            const val = (e.target as HTMLInputElement).checked;
            reduceTransparency = val;
            setReduceTransparency(val);
            applyTransparencyPreference();
          }}
          class="mt-0.5 h-4 w-4 rounded"
          style="accent-color: var(--accent);"
        />
        <div>
          <span class="text-sm font-medium" style="color: var(--text-primary);">
            Reduce transparency
          </span>
          <p class="text-sm mt-1" style="color: var(--text-tertiary);">
            Draw the player and sheets as solid surfaces instead of frosted glass. Turn this on if
            the blur reads badly over artwork, or if it costs frames on a slow device.
          </p>
        </div>
      </label>
      <label class="flex items-start gap-3 cursor-pointer mt-4">
        <div class="w-full">
          <span class="text-sm font-medium" style="color: var(--text-primary);"> Max bitrate </span>
          <p class="text-sm mt-1 mb-2" style="color: var(--text-tertiary);">
            Transcode streams above this rate. Original keeps full quality.
          </p>
          <select
            bind:value={maxBitRate}
            onchange={() => setMaxBitRate(maxBitRate)}
            class="w-full rounded-lg px-3 py-3 text-sm"
            style="background: var(--color-surface-3); color: var(--text-primary); border: var(--border-w) solid var(--border);"
            aria-label="Max bitrate"
          >
            {#each VALID_BITRATES as rate (rate)}
              <option value={rate}>{rate === 0 ? 'Original' : `${rate} kbps`}</option>
            {/each}
          </select>
        </div>
      </label>
      <label class="flex items-start gap-3 cursor-pointer mt-4">
        <input
          type="checkbox"
          checked={autoBitrateEnabled}
          onchange={(e) => {
            const val = (e.target as HTMLInputElement).checked;
            autoBitrateEnabled = val;
            setAutoBitrateEnabled(val);
          }}
          class="mt-0.5 h-4 w-4 rounded accent-[var(--accent)]"
        />
        <div>
          <span class="text-sm font-medium text-[var(--text-primary)]">
            Network-aware quality (Auto)
          </span>
          <p class="text-sm mt-1 text-[var(--text-tertiary)]">
            Automatically step down stream bitrate on slower cellular connections (2G/3G) or when
            data saver is active.
          </p>
        </div>
      </label>
      <label class="flex items-start gap-3 cursor-pointer mt-4">
        <input
          type="checkbox"
          checked={autoplayEnabled}
          onchange={(e) => {
            const val = (e.target as HTMLInputElement).checked;
            autoplayEnabled = val;
            setAutoplayEnabled(val);
          }}
          class="mt-0.5 h-4 w-4 rounded accent-[var(--accent)]"
        />
        <div>
          <span class="text-sm font-medium text-[var(--text-primary)]">
            Autoplay similar tracks
          </span>
          <p class="text-sm mt-1 text-[var(--text-tertiary)]">
            Continue listening seamlessly with similar tracks when the queue reaches its end.
          </p>
        </div>
      </label>
      <div class="flex items-start gap-3 mt-4">
        <div class="w-full">
          <span class="text-sm font-medium" style="color: var(--text-primary);"> Crossfade </span>
          <p class="text-sm mt-1 mb-2" style="color: var(--text-tertiary);">
            Fade between tracks — 2s by default. Choose Off to cut straight to the next track.
          </p>
          <select
            bind:value={crossfade}
            onchange={() => setCrossfadeSeconds(crossfade)}
            class="w-full rounded-lg px-3 py-3 text-sm"
            style="background: var(--color-surface-3); color: var(--text-primary); border: var(--border-w) solid var(--border);"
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
          {#if capabilities.supportsReplayGain}
            <p class="text-sm mt-1 mb-2" style="color: var(--text-tertiary);">
              Normalize loudness using tags stored on your server.
            </p>
            <select
              bind:value={replayGain}
              onchange={() => {
                setReplayGainMode(replayGain);
                player.refreshReplayGain();
              }}
              class="w-full rounded-lg px-3 py-3 text-sm"
              style="background: var(--color-surface-3); color: var(--text-primary); border: var(--border-w) solid var(--border);"
              aria-label="ReplayGain mode"
            >
              {#each VALID_REPLAYGAIN_MODES as mode (mode)}
                <option value={mode}>{mode.charAt(0).toUpperCase() + mode.slice(1)}</option>
              {/each}
            </select>
          {:else}
            <p class="text-sm mt-1" style="color: var(--text-tertiary);">
              Not available: your server does not store the volume tags this uses.
            </p>
          {/if}
        </div>
      </div>
      <div class="flex items-start gap-3 mt-4">
        <div class="w-full">
          <span class="text-sm font-medium text-[var(--text-primary)]">
            Acoustic comfort preset
          </span>
          <p class="text-sm mt-1 mb-2 text-[var(--text-tertiary)]">
            Choose a default equalization curve. Fine-tuning bands is always reachable from the
            dock.
          </p>
          <select
            value={acoustic.presetId}
            onchange={(e) => {
              const id = (e.target as HTMLSelectElement).value;
              if (id !== 'custom') {
                void acoustic.selectPreset(id as Exclude<EqPresetId, 'custom'>);
              }
            }}
            class="w-full rounded-lg px-3 py-3 text-sm bg-[var(--color-surface-3)] text-[var(--text-primary)] border border-[var(--border)]"
            aria-label="Acoustic comfort preset"
          >
            {#each EQ_PRESETS as preset (preset.id)}
              <option value={preset.id}>{preset.label}</option>
            {/each}
            {#if acoustic.presetId === 'custom'}
              <option value="custom" disabled>Custom (band-tuned)</option>
            {/if}
          </select>
        </div>
      </div>
      <div class="flex items-start gap-3 mt-4">
        <div class="w-full">
          <span class="text-sm font-medium text-[var(--text-primary)]"> Default sleep timer </span>
          <p class="text-sm mt-1 mb-2 text-[var(--text-tertiary)]">
            Starting length for sleep wind-down timers.
          </p>
          <select
            bind:value={defaultSleepMinutes}
            onchange={() => setDefaultSleepMinutes(defaultSleepMinutes)}
            class="w-full rounded-lg px-3 py-3 text-sm bg-[var(--color-surface-3)] text-[var(--text-primary)] border border-[var(--border)]"
            aria-label="Default sleep timer"
          >
            {#each VALID_SLEEP_MINUTES as mins (mins)}
              <option value={mins}>{mins} minutes</option>
            {/each}
          </select>
        </div>
      </div>
      <label class="flex items-start gap-3 cursor-pointer mt-4">
        <input
          type="checkbox"
          checked={lrclibEnabled}
          onchange={(e) => {
            const val = (e.target as HTMLInputElement).checked;
            lrclibEnabled = val;
            setLrclibEnabled(val);
          }}
          class="mt-0.5 h-4 w-4 rounded accent-[var(--accent)]"
        />
        <div>
          <span class="text-sm font-medium text-[var(--text-primary)]">
            External lyrics fallback (LRCLIB)
          </span>
          <p class="text-sm mt-1 text-[var(--text-tertiary)]">
            Off by default. When your server has no lyrics for a track, look up synced lyrics on
            lrclib.net by sending only the track title, artist, album, and duration.
          </p>
        </div>
      </label>
    </div>
  </section>

  <!-- Output -->
  <section class="mb-8" aria-label="Output">
    <div class="flex flex-wrap items-center justify-between gap-2 mb-4">
      <h2 class="flex items-center gap-2 eyebrow">
        <Radio size={14} />
        Output
      </h2>
      {#if player.controllerKind === 'engine'}
        <div class="flex items-center gap-2">
          <button
            type="button"
            onclick={() => void selectOutputDevice(null)}
            disabled={acoustic.switchingDevice}
            class="inline-flex items-center gap-1.5 text-xs font-medium px-2.5 py-1.5 rounded-lg transition-colors text-[var(--text-secondary)] hover:bg-[var(--color-surface-2)] disabled:opacity-50"
          >
            Use System Default
          </button>
          <button
            type="button"
            onclick={() => void acoustic.loadOutputDevices()}
            disabled={acoustic.loadingDevices || acoustic.switchingDevice}
            class="inline-flex items-center gap-1.5 text-xs font-medium px-2.5 py-1.5 rounded-lg transition-colors text-[var(--text-secondary)] hover:bg-[var(--color-surface-2)] disabled:opacity-50"
            aria-label="Refresh audio output devices"
          >
            <RefreshCw
              size={12}
              class={acoustic.loadingDevices ? 'animate-spin' : ''}
              aria-hidden="true"
            />
            {acoustic.loadingDevices ? 'Refreshing…' : 'Refresh devices'}
          </button>
        </div>
      {/if}
    </div>

    <div class="rounded-xl p-5 space-y-4 bg-[var(--color-surface-2)]">
      {#if acoustic.fallbackNotice}
        <div
          class="rounded-lg p-3 text-xs bg-[var(--warning-muted)] border border-[var(--warning)] text-[var(--warning-light)]"
          role="status"
        >
          {acoustic.fallbackNotice}
        </div>
      {/if}

      {#if player.controllerKind === 'engine'}
        <div class="space-y-2" role="radiogroup" aria-label="Audio output device">
          {#if acoustic.outputDevices.length === 0}
            <button
              type="button"
              role="radio"
              aria-checked={true}
              disabled={acoustic.switchingDevice}
              onclick={() => void selectOutputDevice(null)}
              class="flex items-center justify-between gap-3 w-full rounded-lg px-4 py-3 text-left transition-colors border disabled:opacity-60 bg-[var(--accent-tint)] border-[var(--accent-tint-border)]"
            >
              <div class="min-w-0">
                <div class="flex items-center gap-2">
                  <span class="text-sm font-medium text-[var(--text-primary)]">System Default</span>
                  <span
                    class="inline-flex items-center gap-1.5 text-xs font-medium text-[var(--accent)]"
                  >
                    <span class="h-2 w-2 rounded-full bg-[var(--accent)]" aria-hidden="true"></span>
                    Active
                  </span>
                </div>
                <p class="text-xs mt-0.5 text-[var(--text-tertiary)]">
                  Follows your operating system default audio output device
                </p>
              </div>
            </button>
          {:else}
            {#each acoustic.outputDevices as device (device.id)}
              {@const isActive = acoustic.deviceInfo?.id === device.id}
              {@const hostLabel = formatHostLabel(device.host, device.sharedMode)}
              <button
                type="button"
                role="radio"
                aria-checked={isActive}
                disabled={acoustic.switchingDevice}
                onclick={() => void selectOutputDevice(device.id)}
                class="flex items-center justify-between gap-3 w-full rounded-lg px-4 py-3 text-left transition-colors border disabled:opacity-60 {isActive
                  ? 'bg-[var(--accent-tint)] border-[var(--accent-tint-border)]'
                  : 'bg-[var(--color-surface-3)] border-[var(--border)] hover:border-[var(--text-tertiary)]'}"
              >
                <div class="min-w-0">
                  <div class="flex flex-wrap items-center gap-2">
                    <span class="text-sm font-medium text-[var(--text-primary)] truncate">
                      {device.name}
                    </span>
                    {#if isActive}
                      <span
                        class="inline-flex items-center gap-1.5 text-xs font-medium text-[var(--accent)]"
                      >
                        <span class="h-2 w-2 rounded-full bg-[var(--accent)]" aria-hidden="true"
                        ></span>
                        Active
                      </span>
                    {/if}
                    {#if device.isDefault}
                      <span class="text-xs text-[var(--text-tertiary)]">OS Default</span>
                    {/if}
                  </div>
                  <p class="text-xs mt-0.5 tabular-nums text-[var(--text-tertiary)]">
                    {(device.sampleRate / 1000).toFixed(1)} kHz · {device.channels}ch · {formatOptionBuffer(
                      device.minBufferFrames,
                      device.maxBufferFrames,
                    )}{#if hostLabel}
                      · {hostLabel}{/if}
                  </p>
                </div>
              </button>
            {/each}
          {/if}
        </div>
      {/if}

      {#if player.controllerKind === 'engine' && acoustic.outputError}
        <InlineError message={acoustic.outputError} />
      {/if}

      {#if deviceAudio}
        <dl class="grid grid-cols-1 sm:grid-cols-2 gap-2.5 text-xs">
          <div class="rounded-lg p-3 bg-[var(--color-surface-3)] border border-[var(--border)]">
            <dt class="meta text-[var(--text-tertiary)]">Active Engine</dt>
            <dd class="mt-0.5 font-medium text-[var(--text-primary)]">
              {player.controllerKind === 'engine'
                ? 'Native Rust Audio Engine'
                : player.controllerKind === 'native'
                  ? 'Mobile Native Audio'
                  : 'Browser Web Audio'}
            </dd>
          </div>
          <div class="rounded-lg p-3 bg-[var(--color-surface-3)] border border-[var(--border)]">
            <dt class="meta text-[var(--text-tertiary)]">Device Output</dt>
            <dd class="mt-0.5 font-medium text-[var(--text-primary)] tabular-nums">
              {deviceAudio.deviceName ? `${deviceAudio.deviceName} · ` : ''}{deviceAudio.sampleRate
                ? `${(deviceAudio.sampleRate / 1000).toFixed(1)} kHz`
                : 'Default rate'} · {deviceAudio.maxChannelCount}ch
            </dd>
          </div>
          <div class="rounded-lg p-3 bg-[var(--color-surface-3)] border border-[var(--border)]">
            <dt class="meta text-[var(--text-tertiary)]">Buffer Size</dt>
            <dd class="mt-0.5 font-medium text-[var(--text-primary)] tabular-nums">
              {#if player.controllerKind === 'engine'}
                {deviceAudio.bufferSummary ?? 'OS default buffer'}
              {:else}
                Browser / OS managed
              {/if}
            </dd>
          </div>
          <div class="rounded-lg p-3 bg-[var(--color-surface-3)] border border-[var(--border)]">
            <dt class="meta text-[var(--text-tertiary)]">Output Path</dt>
            <dd class="mt-0.5 font-medium text-[var(--text-primary)]">
              {#if deviceAudio.sharedMode || deviceAudio.host === 'wasapi'}
                WASAPI · Shared mode (Windows mixer)
              {:else}
                {deviceAudio.outputSummary}
              {/if}
            </dd>
          </div>
        </dl>

        {#if player.controllerKind === 'engine' && (deviceAudio.sharedMode || deviceAudio.host === 'wasapi')}
          <p class="text-xs text-[var(--text-tertiary)]">
            Windows playback uses WASAPI shared mode through the Windows audio mixer; host
            sample-rate conversion may apply and exclusive mode is not used.
          </p>
        {:else if player.controllerKind !== 'engine'}
          <p class="text-xs text-[var(--text-tertiary)]">
            Hardware device switching is active when running the native desktop audio engine.
            Current playback follows your browser or OS default output.
          </p>
        {/if}
      {:else}
        <p class="meta text-[var(--text-tertiary)]">Inspecting active audio device…</p>
      {/if}
    </div>
  </section>

  <!-- Storage -->
  <section class="mb-8">
    <h2 class="flex items-center gap-2 eyebrow mb-4">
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
            aria-valuenow={cachePercent()}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-label="Storage usage"
          >
            <div
              class="h-2 rounded-full transition-[width] duration-slow ease-out"
              style="background: var(--accent); width: {cachePercent()}%;"
            ></div>
          </div>
          <div class="flex justify-between items-center mt-2">
            <p class="text-sm" style="color: var(--text-tertiary);">
              {downloads.storageUsage.track_count} tracks
            </p>
            <p class="meta" style="color: var(--text-muted);">{formatGb(maxCacheBytes)} GB max</p>
          </div>
        </div>
      {:else}
        <p class="text-sm" style="color: var(--text-tertiary);">Loading storage info...</p>
      {/if}
      <!-- Cap + retention + manual sweep (ticket 15): these inputs are the only
           callers of set_max_cache_size / set_download_ttl / cleanup_downloads,
           so the backend's hardcoded 5 GB / 30 days become user settings. -->
      <div class="pt-4" style="border-top: var(--border-w) solid var(--border);">
        <span class="text-sm font-medium" style="color: var(--text-primary);">Download limits</span>
        <p class="text-sm mt-1" style="color: var(--text-tertiary);">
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
              class="w-32 rounded-lg px-3 py-2.5 text-sm"
              style="background: var(--color-surface-3); color: var(--text-primary); border: var(--border-w) solid var(--border);"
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
              class="w-32 rounded-lg px-3 py-2.5 text-sm"
              style="background: var(--color-surface-3); color: var(--text-primary); border: var(--border-w) solid var(--border);"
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
          <p class="text-sm mt-3" style="color: var(--text-secondary);" role="status">
            {limitMessage}
          </p>
        {/if}
        {#if limitError}
          <InlineError message={limitError} class="mt-3" />
        {/if}
      </div>

      <!-- Downloads folder (review: the default is a cache path the OS may
           clear). Only *new* downloads use the folder — earlier files keep the
           absolute paths recorded for them — and Resonance keeps no backup of
           either, which the copy states rather than implies. -->
      <div class="pt-4" style="border-top: var(--border-w) solid var(--border);">
        <span class="text-sm font-medium" style="color: var(--text-primary);">
          Downloads folder
        </span>
        <p class="text-sm mt-1" style="color: var(--text-tertiary);">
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
              class="w-full rounded-lg px-3 py-2.5 text-sm font-mono"
              style="background: var(--color-surface-3); color: var(--text-primary); border: var(--border-w) solid var(--border);"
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
          <p class="text-sm mt-3" style="color: var(--text-secondary);" role="status">
            {dirMessage}
          </p>
        {/if}
        {#if dirError}
          <InlineError message={dirError} class="mt-3" />
        {/if}
      </div>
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
          aria-describedby="wipe-desc wipe-limits"
        >
          <p id="wipe-title" class="sr-only">Confirm delete all data</p>
          <p id="wipe-desc" class="text-sm mb-2" style="color: var(--text-secondary);">
            Permanently delete library cache, downloads, queue, saved servers, and preferences. You
            will be signed out. There is no undo in the app.
          </p>
          <!-- The limit the app cannot overcome, stated before the button rather
               than discovered afterwards: VACUUM + `secure_delete` raise the bar,
               they do not guarantee the old blocks are unrecoverable (flash
               wear-levelling, copy-on-write file systems), and nothing outside the
               app's own directories is in reach. Mirrors PRIVACY.md. -->
          <p id="wipe-limits" class="text-xs mb-4" style="color: var(--text-tertiary);">
            Not a secure erase: the database is rewritten and downloads are removed, but the app
            cannot guarantee the old data is unrecoverable from the disk, and it cannot reach
            anything you backed up or synced elsewhere.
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

  <!-- Security -->
  <section class="mb-8">
    <h2 class="flex items-center gap-2 eyebrow mb-4">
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
          <p class="text-sm mt-1" style="color: var(--text-tertiary);">
            Refuse logins to public servers over plain HTTP (the default). Switching it off lets you
            type the hostname to confirm instead. Loopback/LAN servers are never blocked by this —
            they take a one-time warning, remembered per server and revocable below.
          </p>
        </div>
      </label>

      {#if auth.allowInsecure}
        <div class="mt-4 pt-4" style="border-top: var(--border-w) solid var(--border);">
          <span class="text-sm font-medium" style="color: var(--text-primary);">
            Unencrypted connection acknowledged
          </span>
          <p class="text-sm mt-1" style="color: var(--text-tertiary);">
            You allowed Resonance to keep connecting to {auth.serverUrl} over plain HTTP, so this session
            skips the cleartext warning. Your traffic is still not encrypted. Revoking does not sign you
            out — the next login simply asks again.
          </p>
          <button type="button" onclick={revokeHttpAck} class="btn btn-secondary mt-3">
            Revoke acknowledgment
          </button>
          {#if ackRevoked}
            <p class="text-sm mt-2" style="color: var(--text-secondary);" role="status">
              Acknowledgment revoked — you will be asked to confirm again at the next login.
            </p>
          {/if}
          {#if ackError}
            <InlineError message={ackError} class="mt-2" />
          {/if}
        </div>
      {/if}
    </div>
  </section>

  <!-- About -->
  <section>
    <h2 class="eyebrow mb-4">About</h2>
    <div class="rounded-xl p-5 space-y-4" style="background: var(--color-surface-2);">
      <div class="flex justify-between items-center">
        <span class="text-sm" style="color: var(--text-tertiary);">Version</span>
        <span class="text-sm" style="color: var(--text-primary);">{APP_VERSION}</span>
      </div>
      <div class="flex justify-between items-center">
        <span class="text-sm" style="color: var(--text-tertiary);">Build</span>
        <span class="text-sm" style="color: var(--text-primary);">{getPlatformDisplayLabel()}</span>
      </div>

      <div class="border-t pt-4 space-y-3" style="border-color: var(--border-subtle);">
        <label class="flex items-center justify-between gap-3 cursor-pointer">
          <span class="text-sm" style="color: var(--text-secondary);">
            Check for updates on startup
          </span>
          <input
            type="checkbox"
            class="touch-44"
            checked={updater.checkOnStartup}
            onchange={(e) => updater.setCheckOnStartup(e.currentTarget.checked)}
          />
        </label>
        <p class="text-xs" style="color: var(--text-tertiary);">
          The check reads a single signed file from this project's GitHub Releases. It sends no
          account, device or listening data, and it is the only request the app makes outside your
          own server.
        </p>

        <div class="flex flex-wrap items-center gap-3">
          <button
            type="button"
            class="btn btn-secondary px-4 py-2 text-sm touch-44"
            disabled={updater.status === 'checking' ||
              updater.status === 'downloading' ||
              updater.status === 'installing'}
            onclick={() => updater.check({ manual: true })}
          >
            {updater.status === 'checking' ? 'Checking…' : 'Check for updates'}
          </button>
          {#if updater.available}
            <button
              type="button"
              class="btn btn-primary px-4 py-2 text-sm touch-44"
              disabled={updater.status === 'downloading' || updater.status === 'installing'}
              onclick={() => updater.install()}
            >
              {#if updater.status === 'downloading'}
                Downloading{updater.progress === null ? '…' : ` ${updater.progress}%`}
              {:else if updater.status === 'installing'}
                Installing…
              {:else}
                Install v{updater.available.version} &amp; restart
              {/if}
            </button>
          {/if}
        </div>

        <p class="text-sm" aria-live="polite" style="color: var(--text-secondary);">
          {#if updater.status === 'error'}
            <span role="alert" style="color: var(--warning);">
              Could not check for updates: {updater.error}
            </span>
          {:else if updater.available}
            Version {updater.available.version} is available.
          {:else if updater.status === 'checking'}
            Checking…
          {:else if updater.status === 'downloading'}
            Downloading the update…
          {:else if updater.status === 'installing'}
            Installing — the app will restart.
          {:else if updater.status === 'idle' && updater.checked}
            You are up to date.
          {/if}
        </p>
      </div>
    </div>
  </section>
</div>

<CommandPalette />
