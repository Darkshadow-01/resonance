import { buildSubsonicUrl } from './subsonic';

/** True when running inside Tauri (custom cover:// protocol available). */
export function isTauri(): boolean {
  return (
    typeof window !== 'undefined' &&
    '__TAURI_INTERNALS__' in window &&
    !('__RESONANCE_WEB_SHIM__' in window)
  );
}

/**
 * Cover image URL.
 * - In Tauri: credential-free `cover://` protocol (Rust signs + LRU-caches).
 * - Fallback (tests / non-Tauri / web preview): SVG cover for demo mode or direct Subsonic URL.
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
  if (typeof window !== 'undefined' && '__RESONANCE_WEB_SHIM__' in window) {
    const win = window as unknown as {
      __RESONANCE_DEMO_HOST__?: string;
      __RESONANCE_DEMO_COVER_URL__?: (id: string) => string;
    };
    const isDemo =
      auth.serverUrl === win.__RESONANCE_DEMO_HOST__ ||
      (!!auth.serverUrl && /^https?:\/\/(localhost|127\.0\.0\.1)(:|\/|$)/i.test(auth.serverUrl));
    if (isDemo && win.__RESONANCE_DEMO_COVER_URL__) {
      return win.__RESONANCE_DEMO_COVER_URL__(coverArt);
    }
  }
  if (!auth.serverUrl || !auth.username || !auth.token || !auth.salt) return null;
  const url = buildSubsonicUrl(auth.serverUrl, 'getCoverArt', auth.username, auth.token, auth.salt);
  url.searchParams.set('id', coverArt);
  url.searchParams.set('size', size);
  return url.toString();
}

/**
 * Credential-free URL for a third-party artist image
 * (`getArtistInfo.image_url` — an arbitrary URL handed to us by the server).
 *
 * In Tauri the tightened CSP (`img-src 'self' data: cover:`) blocks remote
 * `http(s)` images outright, so the URL is wrapped in our own protocol:
 * `cover://localhost/remote?url=…`. Rust validates it (http/https only, and
 * either this server's own host or a public IP — no SSRF into the local
 * network), fetches it with redirects off, sniffs the bytes as a real image
 * and caches it for a few minutes. Failures come back as 404, which the
 * `<img>` sink already treats as "show the letter art".
 *
 * Outside Tauri (unit tests, plain browser — no custom protocol, no Tauri CSP)
 * the URL is returned unchanged; it still only renders after the caller's
 * scheme allowlist. Returns null for empty input.
 */
export function getRemoteImageUrl(url: string | null | undefined): string | null {
  if (!url) return null;
  return isTauri() ? `cover://localhost/remote?url=${encodeURIComponent(url)}` : url;
}
