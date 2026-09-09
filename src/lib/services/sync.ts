import { invoke } from '@tauri-apps/api/core';

export async function triggerSync(): Promise<{ ok: boolean; error?: string }> {
  try {
    await invoke('start_sync');
    return { ok: true };
  } catch (error) {
    return { ok: false, error: String(error) };
  }
}
