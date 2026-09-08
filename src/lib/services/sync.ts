import { invoke } from '@tauri-apps/api/core';
import { toast } from '$lib/stores/toast.svelte';

export async function triggerSync(): Promise<void> {
  try {
    await invoke('start_sync');
    toast.success('Sync complete', 'Library updated successfully');
  } catch (error) {
    toast.error('Sync failed', 'Unable to update library');
    throw error;
  }
}
