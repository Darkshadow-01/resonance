import { invoke } from '@tauri-apps/api/core';
import type { TrackRow } from './types';

/**
 * Folder browsing — the one browse surface with no local mirror behind it.
 *
 * Every other route in this app reads the synced library (SQLite) and therefore
 * works offline. A directory tree exists **only on the server**, so these two
 * calls are inherently remote: they are rate-limited on the Rust side, and a
 * failure is propagated instead of being dressed up as an empty folder. "There
 * are no files here" and "the server did not answer" must never look the same
 * in a file tree.
 *
 * The server's ids are the only navigable state (Subsonic has no browse-by-path
 * verb), which is why the route is keyed by them and a breadcrumb cannot be
 * rebuilt locally.
 */

/** One row of a folder listing: a folder to open, or a song to play. */
export interface DirectoryEntry {
  /** `true` → navigate into `track.id`; `false` → `track` is a playable song. */
  is_dir: boolean;
  track: TrackRow;
}

export interface DirectoryListing {
  /** `''` at the root, which is reached without an id. */
  id: string;
  name: string;
  entries: DirectoryEntry[];
}

/**
 * Read one server directory (Subsonic `getMusicDirectory`), or the whole
 * library root when `id` is `null`.
 */
export async function getMusicDirectory(id: string | null): Promise<DirectoryListing> {
  return await invoke<DirectoryListing>('get_music_directory', { id });
}
