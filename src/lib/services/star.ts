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
