import { invoke } from '@tauri-apps/api/core';

/**
 * Builds the common query parameters for a Subsonic API request.
 */
export function buildSubsonicUrl(
  serverUrl: string,
  endpoint: string,
  username: string,
  token: string,
  salt: string,
): URL {
  // Trim trailing slash from serverUrl
  const baseUrl = serverUrl.replace(/\/$/, '');

  // Make sure endpoint starts with /rest/
  const path = endpoint.startsWith('/rest/') ? endpoint : `/rest/${endpoint}`;

  const url = new URL(`${baseUrl}${path}`);

  // Add required auth params
  url.searchParams.set('u', username);
  url.searchParams.set('t', token);
  url.searchParams.set('s', salt);
  url.searchParams.set('v', '1.16.1');
  url.searchParams.set('c', 'resonance');
  url.searchParams.set('f', 'json');

  return url;
}

/**
 * Ping the server to verify connectivity and credentials.
 * Delegates to Rust IPC — the webview never handles the full auth URL.
 */
export async function pingServer(
  serverUrl: string,
  username: string,
  token: string,
  salt: string,
): Promise<boolean> {
  try {
    await invoke('ping_server', { serverUrl, username, token, salt });
    return true;
  } catch (error: unknown) {
    if (error && typeof error === 'object' && 'message' in error) {
      throw new Error(String((error as { message: unknown }).message), { cause: error });
    }
    throw error instanceof Error ? error : new Error(String(error), { cause: error });
  }
}
