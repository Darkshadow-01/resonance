import { invoke } from '@tauri-apps/api/core';

export async function starEntity(
  id: string,
  entityType: 'track' | 'album' | 'artist',
): Promise<void> {
  await invoke('star_entity_cmd', { id, entityType, star: true });
}

export async function unstarEntity(
  id: string,
  entityType: 'track' | 'album' | 'artist',
): Promise<void> {
  await invoke('star_entity_cmd', { id, entityType, star: false });
}

/**
 * Light favorites refresh: server getStarred2 reconcile into local flags.
 * Non-fatal on backend failure (local stars kept). No full library scan.
 */
export async function refreshStarred(): Promise<void> {
  await invoke('refresh_starred');
}
