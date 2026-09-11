import { triggerSync } from './sync';

interface SyncDependencies {
  auth: {
    serverUrl: string | null;
    username: string | null;
    token: string | null;
    salt: string | null;
  };
  toast: {
    success(title: string, message: string): void;
    error(title: string, message: string): void;
  };
  syncProgress: {
    startSync(): void;
    completeSync(): void;
    failSync(error: string): void;
  };
}

interface SyncOptions {
  onSuccess?: () => void | Promise<void>;
  onError?: (error: string) => void;
}

export async function runSyncWithDeps(
  deps: SyncDependencies,
  options: SyncOptions = {},
): Promise<void> {
  if (!deps.auth.serverUrl || !deps.auth.username || !deps.auth.token || !deps.auth.salt) return;

  deps.syncProgress.startSync();
  try {
    const result = await triggerSync();
    if (result.ok) {
      deps.syncProgress.completeSync();
      deps.toast.success('Sync complete', 'Library updated successfully');
      await options.onSuccess?.();
    } else {
      const msg = result.error ?? 'Unknown error';
      deps.syncProgress.failSync(msg);
      deps.toast.error('Sync failed', 'Unable to update library');
      options.onError?.(msg);
    }
  } catch (e: unknown) {
    const msg = e instanceof Error ? e.message : 'Sync failed';
    deps.syncProgress.failSync(msg);
    options.onError?.(msg);
  }
}

import { auth } from '$lib/stores/auth.svelte';
import { toast } from '$lib/stores/toast.svelte';
import { syncProgress } from '$lib/stores/sync-progress.svelte';

export async function runSync(options: SyncOptions = {}): Promise<void> {
  return runSyncWithDeps({ auth, toast, syncProgress }, options);
}
