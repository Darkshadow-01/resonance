import { buildSubsonicUrl } from './subsonic';

/** True when running inside Tauri (custom cover:// protocol available). */
function isTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

/**
 * Cover image URL.
 * - In Tauri: credential-free `cover://` protocol (Rust signs + LRU-caches).
 * - Fallback (tests / non-Tauri): direct Subsonic URL with auth query params.
 */
export function getCoverArtUrl(
  auth: {
    serverUrl: string | null;
    username: string | null;
    token: string | null;
    salt: string | null;
  },
  coverArt: string | null,
  size = '300',
): string | null {
  if (!coverArt) return null;
  if (isTauri()) {
    // Matches Tauri origin form cover://localhost/<path> on Linux/macOS.
    return `cover://localhost/${encodeURIComponent(coverArt)}?size=${encodeURIComponent(size)}`;
  }
  if (!auth.serverUrl || !auth.username || !auth.token || !auth.salt) return null;
  const url = buildSubsonicUrl(auth.serverUrl, 'getCoverArt', auth.username, auth.token, auth.salt);
  url.searchParams.set('id', coverArt);
  url.searchParams.set('size', size);
  return url.toString();
}
