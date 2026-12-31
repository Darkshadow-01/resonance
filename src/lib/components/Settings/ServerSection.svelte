<script lang="ts">
  import { auth } from '$lib/stores/auth.svelte';
  import { player } from '$lib/stores/player.svelte';
  import { goto } from '$app/navigation';
  import { makeServerId } from '$lib/services/auth';
  import { runSync, runFullSync } from '$lib/services/sync';
  import {
    clearOfflineMutations,
    clearPlaylistSnapshots,
    flushOfflineMutations,
  } from '$lib/services/offline-outbox';
  import { getMusicFolders, setMusicFolder, type MusicFolder } from '$lib/services/music-folders';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import { isDemoMode, setDemoMode } from '$lib/services/demoMode';
  import { toast } from '$lib/stores/toast.svelte';
  import InlineError from '$lib/components/Common/InlineError.svelte';
  import {
    Server,
    Settings,
    RefreshCw,
    Database,
    LogOut,
    FolderOpen,
    Check,
    X,
  } from '@lucide/svelte';

  let {
    onMultiLibraryChange,
  }: {
    onMultiLibraryChange?: (hasMultiple: boolean) => void;
  } = $props();

  let isSyncing = $state(false);
  let syncMessage = $state('');
  let showSignOutConfirm = $state(false);
  let switchError = $state('');

  let musicFolders = $state<MusicFolder[]>([]);
  let selectedFolderId = $state<number | null>(null);
  let isChangingFolder = $state(false);
  let folderError = $state('');
  let folderAttempt = $state(0);

  function isActiveServer(id: string): boolean {
    const s = auth.servers.find((x) => x.id === id);
    if (!s || !auth.serverUrl || !auth.username) return false;
    return s.serverUrl === auth.serverUrl && s.username === auth.username;
  }

  function currentOutgoingServerId(): string {
    return auth.serverUrl && auth.username ? makeServerId(auth.serverUrl, auth.username) : '';
  }

  async function switchToServer(id: string) {
    switchError = '';
    const outgoing = currentOutgoingServerId();
    try {
      const ok = await auth.switchTo(id);
      if (ok) {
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
    const demo = wasActive && isDemoMode();
    try {
      await auth.removeServer(id);
      if (wasActive) {
        player.clearQueue();
        clearPlaylistSnapshots();
        await clearOfflineMutations(outgoing);
      }
      if (demo) {
        setDemoMode(false);
        await goto('/login');
        window.location.reload();
      }
    } catch (e) {
      switchError = sanitizeErrorMessage(e, 'Could not remove server.');
    }
  }

  async function sync() {
    await runLibrarySync(runSync);
  }

  async function fullResync() {
    await runLibrarySync(runFullSync);
  }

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

  $effect(() => {
    const server = auth.isAuthenticated ? auth.serverUrl : null;
    if (server) {
      void loadMusicFolders();
    } else {
      musicFolders = [];
      selectedFolderId = null;
      folderError = '';
      onMultiLibraryChange?.(false);
    }
  });

  async function loadMusicFolders() {
    try {
      const res = await getMusicFolders();
      musicFolders = res.folders;
      selectedFolderId = res.selectedId;
      onMultiLibraryChange?.(res.folders.length > 1);
    } catch (e: unknown) {
      musicFolders = [];
      selectedFolderId = null;
      onMultiLibraryChange?.(false);
      console.error('Could not load music folders:', sanitizeErrorMessage(e));
    }
  }

  async function changeFolder(event: Event & { currentTarget: { value: string } }) {
    const raw = event.currentTarget.value;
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
      void runLibrarySync(runFullSync);
    } catch (e: unknown) {
      folderError = sanitizeErrorMessage(e, 'Could not change the library folder.');
      folderAttempt += 1;
    } finally {
      isChangingFolder = false;
    }
  }
</script>

<!-- Server -->
<section id="server" class="mb-8 scroll-mt-24">
  <h2 class="flex items-center gap-2 eyebrow mb-4">
    <Server size={14} aria-hidden="true" />
    Server
  </h2>
  <div class="rounded-xl p-5 space-y-4 bg-[var(--color-surface-2)]">
    <div class="flex justify-between items-center gap-3">
      <span class="text-sm text-[var(--text-tertiary)]">URL</span>
      <span class="text-sm font-mono truncate text-[var(--text-primary)]">{auth.serverUrl}</span>
    </div>
    <div class="flex justify-between items-center gap-3">
      <span class="text-sm text-[var(--text-tertiary)]">Username</span>
      <span class="text-sm truncate text-[var(--text-primary)]">{auth.username}</span>
    </div>
  </div>

  {#if auth.keychainWarning}
    <div
      class="mt-4 p-3 rounded-lg text-sm bg-[var(--warning-muted)] border border-[var(--warning)] text-[var(--warning-light)]"
      role="alert"
    >
      {auth.keychainWarning}
    </div>
  {/if}

  {#if auth.servers.length > 1}
    <div class="mt-4 space-y-2">
      <p class="eyebrow mb-2 text-[var(--text-tertiary)]">Saved servers</p>
      {#each auth.servers as server (server.id)}
        <div
          class="flex items-center justify-between gap-3 rounded-xl px-4 py-3 bg-[var(--color-surface-2)]"
        >
          <div class="min-w-0">
            <p class="text-sm truncate text-[var(--text-primary)]">{server.serverUrl}</p>
            <p class="text-xs truncate text-[var(--text-tertiary)]">{server.username}</p>
          </div>
          <div class="flex items-center gap-2 shrink-0">
            {#if isActiveServer(server.id)}
              <span class="inline-flex items-center gap-1 text-sm text-[var(--success-light)]">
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
              class="p-1.5 rounded-full transition-colors hover:bg-white/[0.06] min-h-11 min-w-11 inline-flex items-center justify-center text-[var(--text-tertiary)]"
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
    <Settings size={14} aria-hidden="true" />
    Actions
  </h2>
  <div class="space-y-2">
    <button
      onclick={sync}
      disabled={isSyncing}
      class="flex items-center gap-3 w-full rounded-xl px-5 py-4 text-left transition-colors disabled:opacity-50 bg-[var(--color-surface-2)] hover:bg-[var(--color-surface-3)]"
    >
      <RefreshCw
        size={16}
        class="text-[var(--text-secondary)] {isSyncing ? 'animate-spin' : ''}"
        aria-hidden="true"
      />
      <span class="text-sm font-medium text-[var(--text-primary)]">
        {isSyncing ? 'Syncing...' : 'Sync Library'}
      </span>
    </button>
    <button
      onclick={fullResync}
      disabled={isSyncing}
      class="flex items-center gap-3 w-full rounded-xl px-5 py-4 text-left transition-colors disabled:opacity-50 bg-[var(--color-surface-2)] hover:bg-[var(--color-surface-3)]"
    >
      <Database size={16} class="text-[var(--text-secondary)]" aria-hidden="true" />
      <span class="text-sm font-medium text-[var(--text-primary)]">Full Resync</span>
    </button>
    <p class="text-xs text-[var(--text-tertiary)]">
      Sync picks up what changed since the last run. Full Resync re-reads every album and track —
      much slower, use it when the library looks stale.
    </p>
    <button
      onclick={() => (showSignOutConfirm = true)}
      class="flex items-center gap-3 w-full rounded-xl px-5 py-4 text-left transition-colors bg-[var(--color-surface-2)] hover:bg-[var(--color-surface-3)]"
    >
      <LogOut size={16} class="text-[var(--error-light)]" aria-hidden="true" />
      <span class="text-sm font-medium text-[var(--error-light)]">Sign Out</span>
    </button>
  </div>

  {#if showSignOutConfirm}
    <div
      class="rounded-xl p-5 mt-3 bg-[var(--color-surface-3)]"
      role="alertdialog"
      aria-labelledby="sign-out-title"
      aria-describedby="sign-out-desc"
    >
      <p id="sign-out-title" class="sr-only">Confirm sign out</p>
      <p id="sign-out-desc" class="text-sm mb-4 text-[var(--text-secondary)]">
        Sign out and clear saved credentials? You'll need to log in again.
      </p>
      <div class="flex gap-2">
        <button
          onclick={async () => {
            const outgoing = currentOutgoingServerId();
            const demo = isDemoMode();
            player.clearQueue();
            clearPlaylistSnapshots();
            await clearOfflineMutations(outgoing);
            await auth.logout();
            if (demo) {
              setDemoMode(false);
              await goto('/login');
              window.location.reload();
            } else {
              void goto('/login');
            }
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
      class="mt-3 text-sm {syncMessage === 'Sync complete'
        ? 'text-[var(--success-light)]'
        : 'text-[var(--error-light)]'}"
      role="status"
    >
      {syncMessage}
    </div>
  {/if}
</section>

{#if musicFolders.length > 1}
  <section id="library" class="mb-8 scroll-mt-24">
    <h2 class="flex items-center gap-2 eyebrow mb-4">
      <FolderOpen size={14} aria-hidden="true" />
      Library
    </h2>
    <div class="rounded-xl p-5 space-y-3 bg-[var(--color-surface-2)]">
      {#key folderAttempt}
        <select
          onchange={changeFolder}
          disabled={isChangingFolder}
          aria-label="Music folder"
          class="w-full rounded-lg px-3 py-3 text-sm bg-[var(--color-surface-3)] text-[var(--text-primary)] border border-[var(--border)]"
        >
          <option value="" selected={selectedFolderId === null}>All libraries</option>
          {#each musicFolders as folder (folder.id)}
            <option value={String(folder.id)} selected={selectedFolderId === folder.id}>
              {folder.name}
            </option>
          {/each}
        </select>
      {/key}
      <p class="text-xs text-[var(--text-tertiary)]">
        Sync and browse are scoped to the selected folder. Changing it resyncs the local library.
      </p>
      {#if folderError}
        <InlineError message={folderError} />
      {/if}
    </div>
  </section>
{/if}
