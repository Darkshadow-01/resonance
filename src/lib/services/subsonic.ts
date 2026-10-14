import { invoke } from '@tauri-apps/api/core';
import { redactAuthInText } from '../utils/redact';

/**
 * Query parameter names whose values are credentials (or carry them):
 * Subsonic's `u`/`t`/`s`, the `p` plain-password variant, and the common
 * long-form names. Same spirit as `redact.ts`'s `SHORT_KEYS`/`WORD_KEYS`,
 * plus `api_key`/`p` which that module's text rules don't cover.
 */
const CREDENTIAL_PARAM_KEYS = 'u|t|s|p|password|api_key|token';

/**
 * `?t=…`, `&u=…`, `&p=…` — the key must sit right after a query delimiter
 * (so `?artist=x` can never match its trailing `t=`), the value stops at the
 * next `&`/`#`/whitespace, and it must be non-empty, mirroring `redact.ts`'s
 * "empty `t=` has nothing to leak" rule.
 */
const CREDENTIAL_QUERY_RE = new RegExp(`([?&](?:${CREDENTIAL_PARAM_KEYS})=)[^&#\\s]+`, 'gi');

/**
 * Display-safe form of a URL: replace credential query params with the
 * literal `[redacted]` (the marker `redact.ts` uses), then run the shared
 * text redaction over the result so userinfo (`https://user:pass@host`),
 * `salt=`/`auth=` params, and header-shaped text in an error string are
 * caught too.
 *
 * For error messages, toasts, and logs — NEVER a URL you are about to
 * fetch. A URL with no credential params comes back byte-identical.
 */
export function redactSubsonicUrl(url: string): string {
  if (!url) return url;
  return redactAuthInText(url.replace(CREDENTIAL_QUERY_RE, '$1[redacted]'));
}

/**
 * Builds a credentialed Subsonic API URL.
 *
 * The `u`/`t`/`s` auth params are attached here because the result feeds sinks
 * that cannot send request headers (the non-Tauri `<audio src>` / `<img src>`
 * fallbacks only). Inside Tauri the webview never sees them: audio goes through
 * the credential-free `stream://` protocol (buildStreamUrl below) and cover art
 * through `cover://` (see coverart.ts), while every API call is a Rust
 * `invoke`. This function never logs, and any error it throws is
 * credential-free and does not echo the inputs (a `serverUrl` can carry
 * `user:pass@` userinfo). Pass anything surfaced to the UI through
 * `redactSubsonicUrl` first.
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

  let url: URL;
  try {
    url = new URL(`${baseUrl}${path}`);
  } catch {
    // Never interpolate the input into the message: `serverUrl` may embed
    // `user:pass@host` userinfo and thrown messages reach toasts and logs.
    // (Credentials below are only attached after parsing succeeds.)
    throw new Error('Invalid Subsonic server URL');
  }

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
 * Credential-free player URL: `stream://localhost/<id>[?maxBitRate=N]`.
 *
 * The webview only ever holds this form — `stream_protocol.rs` re-parses it,
 * takes the host from `AuthState` (never from the URL) and mints the
 * credentialed upstream request in Rust, so `u`/`t`/`s` never enter a stream
 * URL, the DOM, `<audio src>`, or a log line (the pair itself lives in the
 * auth store's memory during a session and in the OS keychain at rest). Inside the desktop webview the URL is
 * resolved by Tauri's protocol handler and proxied; the native mobile player
 * asks Rust to mint a direct URL via the `mint_stream_url` command.
 *
 * Bitrate exclusivity: `maxBitRate` is only present when > 0. `0` means
 * "original quality" and Rust then applies `format=raw` instead
 * (subsonic_client::mint_stream_url) — the two never ride together, because a
 * server that receives `format=raw` ignores `maxBitRate`.
 */
export function buildStreamUrl(trackId: string, maxBitRate = 0): string {
  const base = `stream://localhost/${encodeURIComponent(trackId)}`;
  return maxBitRate > 0 ? `${base}?maxBitRate=${encodeURIComponent(String(maxBitRate))}` : base;
}

/**
 * Ping the server to verify connectivity and credentials.
 * Delegates to Rust IPC — the webview never handles the full auth URL.
 * Error messages are passed through `redactSubsonicUrl` on the way out, so a
 * URL-shaped detail from the backend can never leak `u`/`t`/`s` into a toast.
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
      const message = redactSubsonicUrl(String((error as { message: unknown }).message));
      throw new Error(message, { cause: error });
    }
    throw error instanceof Error ? error : new Error(String(error), { cause: error });
  }
}
