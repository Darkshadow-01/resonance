import { invoke } from '@tauri-apps/api/core';
import { auth } from '$lib/stores/auth.svelte';
import { toast } from '$lib/stores/toast.svelte';
import { syncProgress } from '$lib/stores/sync-progress.svelte';

export async function triggerSync(): Promise<{ ok: boolean; error?: string }> {
  try {
    await invoke('start_sync');
    return { ok: true };
  } catch (error) {
    return { ok: false, error: String(error) };
  }
}

interface SyncOptions {
  onSuccess?: () => void | Promise<void>;
  onError?: (error: string) => void;
}

export async function runSync(options: SyncOptions = {}): Promise<void> {
  if (!auth.serverUrl || !auth.username || !auth.token || !auth.salt) return;

  syncProgress.startSync();
  try {
    const result = await triggerSync();
    if (result.ok) {
      syncProgress.completeSync();
      toast.success('Sync complete', 'Library updated successfully');
      await options.onSuccess?.();
    } else {
      const msg = result.error ?? 'Unknown error';
      syncProgress.failSync(msg);
      toast.error('Sync failed', 'Unable to update library');
      options.onError?.(msg);
    }
  } catch (e: unknown) {
    const msg = e instanceof Error ? e.message : 'Sync failed';
    syncProgress.failSync(msg);
    options.onError?.(msg);
  }
}
