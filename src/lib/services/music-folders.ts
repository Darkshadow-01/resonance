import { invoke } from '@tauri-apps/api/core';

/** One server library (Subsonic `getMusicFolders`). */
export interface MusicFolder {
  id: number;
  name: string;
}

/**
 * Ticket 38 — mirrors `MusicFoldersResponse` in `commands/sync.rs` (serde
 * renames it to camelCase): `selectedId: null` means "all libraries", which
 * is the Subsonic default when nothing is persisted.
 */
export interface MusicFoldersResponse {
  folders: MusicFolder[];
  selectedId: number | null;
}

/**
 * List the active server's libraries and the persisted selection.
 *
 * Defensive on the read: an IPC layer that answers with anything but the
 * documented object (the e2e shim's default for an unmodelled command is
 * `[]`) must not crash the settings page — it degrades to "no folders",
 * which is exactly the single-library UI the acceptance criteria ask for.
 */
export async function getMusicFolders(): Promise<MusicFoldersResponse> {
  const raw = await invoke<Partial<MusicFoldersResponse>>('get_music_folders');
  return {
    folders: raw?.folders ?? [],
    selectedId: raw?.selectedId ?? null,
  };
}

/**
 * Select a library (`null` = all libraries). The backend persists the choice
 * and invalidates `last_sync_ts` + `discover_picks`, so the next sync re-derives
 * the whole local library under the new scope — nothing else to call here.
 */
export async function setMusicFolder(id: number | null): Promise<void> {
  await invoke('set_music_folder', { id });
}
