import { invoke } from '@tauri-apps/api/core';
import { secureStorage } from 'tauri-plugin-secure-storage-api';
import { isAndroidRuntime } from '../navigation/platform';

const SALT_CHARS = 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789';
const SALT_LENGTH = 16;

const KEY_SERVERS = 'servers';
const KEY_ACTIVE = 'active_server_id';

/**
 * Low-level key/value credential backend abstraction.
 *
 * Desktop uses `tauri-plugin-secure-storage` (`=1.5.0`, ADR-0010).
 * Android routes to Android Keystore (`plugin:android-keystore|*`) so tokens
 * survive process restarts instead of failing in an unsupported desktop
 * credential store.
 */
export interface StorageDriver {
  getItem(key: string): Promise<string | null>;
  setItem(key: string, value: string): Promise<void>;
  removeItem(key: string): Promise<void>;
}

export const desktopSecureStorageDriver: StorageDriver = {
  getItem: (key) => secureStorage.getItem(key),
  setItem: (key, value) => secureStorage.setItem(key, value),
  removeItem: (key) => secureStorage.removeItem(key),
};

export const androidKeystoreDriver: StorageDriver = {
  getItem: (key) => invoke<string | null>('plugin:android-keystore|get_item', { key }),
  setItem: (key, value) => invoke<void>('plugin:android-keystore|set_item', { key, value }),
  removeItem: (key) => invoke<void>('plugin:android-keystore|remove_item', { key }),
};

let storageDriverOverride: StorageDriver | null = null;

/** Test seam for injecting a mock `StorageDriver`; pass `null` to reset. */
export function setStorageDriverForTesting(driver: StorageDriver | null): void {
  storageDriverOverride = driver;
}

function isWebShimRuntime(): boolean {
  return typeof window !== 'undefined' && '__RESONANCE_WEB_SHIM__' in window;
}

export function resolveStorageDriver(): StorageDriver {
  if (storageDriverOverride) return storageDriverOverride;
  if (isAndroidRuntime() && !isWebShimRuntime()) {
    return androidKeystoreDriver;
  }
  return desktopSecureStorageDriver;
}

/**
 * Result of `derive_subsonic_token` — `md5(password + salt)` computed in the
 * Rust core, never in webview JS (a compromised renderer dependency could
 * otherwise capture the plaintext password at the hash call site).
 */
export interface TokenDerivation {
  token: string;
  salt: string;
}

export interface StoredServer {
  id: string;
  serverUrl: string;
  username: string;
  token: string;
  salt: string;
  allowInsecure?: boolean;
}

export interface ServerSummary {
  id: string;
  serverUrl: string;
  username: string;
}

/**
 * Generates a random 16-character salt for Subsonic token auth.
 * Uses rejection sampling over Web Crypto API random bytes to eliminate
 * modulo bias: each character in the alphabet has exactly equal probability.
 */
export function generateSalt(): string {
  const result: string[] = [];
  const buf = new Uint8Array(1);
  while (result.length < SALT_LENGTH) {
    crypto.getRandomValues(buf);
    const byte = buf[0];
    if (byte !== undefined && byte < 248) {
      result.push(SALT_CHARS.charAt(byte % SALT_CHARS.length));
    }
  }
  return result.join('');
}

export function makeServerId(serverUrl: string, username: string): string {
  return `${serverUrl.replace(/\/$/, '')}::${username}`.toLowerCase();
}

/**
 * True when `url` parses to the cleartext `http:` scheme.
 *
 * Uses the WHATWG URL parser instead of a `startsWith('http://')` string
 * prefix: the parser lowercases the scheme and trims surrounding whitespace,
 * so `HTTP://host`, ` http://host`, and `Http://host` are all still classified
 * as insecure. The login acknowledgement gate and the shell's security
 * indicator must agree on what "HTTP" means — a prefix check on raw input
 * lets a case trick skip the acknowledgement entirely.
 */
export function isHttpUrl(url: string): boolean {
  try {
    return new URL(url).protocol === 'http:';
  } catch {
    return false;
  }
}

/**
 * Why a keychain operation failed. A read that finds nothing stored is NOT a
 * failure — it is a legitimate empty result. These only describe real
 * secure-storage problems, so callers can refuse destructive read-modify-write
 * cycles instead of mistaking a failure for "the user has no saved servers".
 *
 * - `read`: secure-storage read threw (keychain locked, daemon unavailable, plugin error)
 * - `malformed`: the stored blob exists but cannot be understood (bad JSON / wrong shape)
 * - `write`: secure-storage write/remove threw
 */
export type KeychainFailure = 'read' | 'malformed' | 'write';

/**
 * Typed keychain error. Messages are static, user-safe strings: they never
 * carry the underlying plugin/JSON error text, which could quote stored
 * credential material.
 */
export class KeychainError extends Error {
  readonly failure: KeychainFailure;

  constructor(failure: KeychainFailure, message: string) {
    super(message);
    this.name = 'KeychainError';
    this.failure = failure;
  }
}

const MSG_READ_FAILED =
  'Your saved servers could not be read from the system keychain. Nothing was changed — unlock your keychain and try again.';
const MSG_MALFORMED =
  'Saved servers in the system keychain are unreadable and were left untouched to avoid losing them. Use "Delete All Data" in Settings to start over.';
const MSG_WRITE_FAILED =
  'The system keychain could not be written — nothing was saved. Check keychain access and try again.';

/**
 * Outcome of reading the `servers` blob, with "nothing stored" kept distinct
 * from "the read failed" so no caller can turn a failure into an empty list.
 */
type ServersRead =
  | { status: 'absent' }
  | { status: 'ok'; servers: StoredServer[] }
  | { status: 'malformed' }
  | { status: 'failed' };

function isStoredServer(s: unknown): s is StoredServer {
  return (
    !!s &&
    typeof s === 'object' &&
    typeof (s as StoredServer).id === 'string' &&
    typeof (s as StoredServer).serverUrl === 'string' &&
    typeof (s as StoredServer).username === 'string' &&
    typeof (s as StoredServer).token === 'string' &&
    typeof (s as StoredServer).salt === 'string'
  );
}

async function readServers(): Promise<ServersRead> {
  let raw: string | null;
  try {
    raw = await resolveStorageDriver().getItem(KEY_SERVERS);
  } catch {
    // Underlying error text is deliberately dropped: it must not leak into
    // messages, logs, or the UI. The failure kind is what callers need.
    return { status: 'failed' };
  }
  if (!raw) return { status: 'absent' };
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    // JSON.parse messages can quote the source text — never propagate them.
    return { status: 'malformed' };
  }
  if (!Array.isArray(parsed)) return { status: 'malformed' };
  const servers = parsed.filter(isStoredServer);
  if (parsed.length > 0 && servers.length === 0) return { status: 'malformed' };
  return { status: 'ok', servers };
}

/**
 * Read the server list for callers that must never treat a failure as
 * "empty". Throws KeychainError ('read' | 'malformed') instead of returning [].
 */
async function requireServers(): Promise<StoredServer[]> {
  const read = await readServers();
  switch (read.status) {
    case 'absent':
      return [];
    case 'ok':
      return read.servers;
    case 'failed':
      throw new KeychainError('read', MSG_READ_FAILED);
    case 'malformed':
      throw new KeychainError('malformed', MSG_MALFORMED);
  }
}

async function readKey(key: string): Promise<string | null> {
  try {
    return await resolveStorageDriver().getItem(key);
  } catch {
    throw new KeychainError('read', MSG_READ_FAILED);
  }
}

async function writeKey(key: string, value: string): Promise<void> {
  try {
    await resolveStorageDriver().setItem(key, value);
  } catch {
    throw new KeychainError('write', MSG_WRITE_FAILED);
  }
}

async function removeKey(key: string): Promise<void> {
  try {
    await resolveStorageDriver().removeItem(key);
  } catch {
    throw new KeychainError('write', MSG_WRITE_FAILED);
  }
}

async function writeServers(servers: StoredServer[]): Promise<void> {
  await writeKey(KEY_SERVERS, JSON.stringify(servers));
}

/** One-time migrate flat keys into servers[] if present. */
async function migrateFlatKeys(servers: StoredServer[]): Promise<StoredServer[]> {
  if (servers.length > 0) return servers;
  // A read failure here must abort before any write — never clobber the blob.
  const serverUrl = await readKey('serverUrl');
  const username = await readKey('username');
  const token = await readKey('token');
  const salt = await readKey('salt');
  if (serverUrl && username && token && salt) {
    const allowInsecure = (await readKey('allowInsecure')) === '1';
    const entry: StoredServer = {
      id: makeServerId(serverUrl, username),
      serverUrl,
      username,
      token,
      salt,
      allowInsecure,
    };
    await writeServers([entry]);
    await writeKey(KEY_ACTIVE, entry.id);
    // Remove legacy flat keys
    for (const k of ['serverUrl', 'username', 'token', 'salt', 'allowInsecure']) {
      await removeKey(k);
    }
    return [entry];
  }
  return servers;
}

/**
 * Saves or updates a server in the multi-server keychain and sets it active.
 * We do not store the raw password.
 * `allowInsecure` is only written when the user confirmed HTTP (cleartext) login.
 *
 * Throws KeychainError ('read' | 'malformed') BEFORE any write when the
 * existing server list could not be read — a failed read must never turn
 * into an overwrite of the saved-server blob.
 */
export async function saveCredentials(
  serverUrl: string,
  username: string,
  token: string,
  salt: string,
  allowInsecure = false,
): Promise<void> {
  const servers = await requireServers();
  const existing = await migrateFlatKeys(servers);
  const id = makeServerId(serverUrl, username);
  const entry: StoredServer = { id, serverUrl, username, token, salt, allowInsecure };
  const idx = existing.findIndex((s) => s.id === id);
  if (idx >= 0) existing[idx] = entry;
  else existing.push(entry);
  await writeServers(existing);
  await writeKey(KEY_ACTIVE, id);
  if (allowInsecure) {
    await writeKey('allowInsecure', '1');
  } else {
    await removeKey('allowInsecure');
  }
}

/** List saved servers without secrets. Throws KeychainError if unreadable. */
export async function listServers(): Promise<ServerSummary[]> {
  const servers = await migrateFlatKeys(await requireServers());
  return servers.map((s) => ({ id: s.id, serverUrl: s.serverUrl, username: s.username }));
}

/**
 * Credentials for one saved server, plus the cleartext-HTTP acknowledgement
 * recorded at login. `allowInsecure` is per-server state from the keychain —
 * it is what the shell's security indicator renders from.
 */
export interface LoadedCredentials {
  serverUrl: string;
  username: string;
  token: string;
  salt: string;
  allowInsecure: boolean;
}

/**
 * Activate a saved server. Returns credentials for updateAuth.
 * Returns null only when the id is genuinely not saved; throws KeychainError
 * when the list could not be read at all.
 */
export async function switchServer(id: string): Promise<LoadedCredentials | null> {
  const servers = await migrateFlatKeys(await requireServers());
  const found = servers.find((s) => s.id === id);
  if (!found) return null;
  await writeKey(KEY_ACTIVE, id);
  if (found.allowInsecure) {
    await writeKey('allowInsecure', '1');
  } else {
    await removeKey('allowInsecure');
  }
  return {
    serverUrl: found.serverUrl,
    username: found.username,
    token: found.token,
    salt: found.salt,
    allowInsecure: found.allowInsecure === true,
  };
}

/**
 * Remove one server from the keychain. Clears active if it was active.
 * Throws KeychainError ('read' | 'malformed') BEFORE any write when the list
 * could not be read — never clobbers the blob with a partial result.
 */
export async function removeServer(id: string): Promise<void> {
  const servers = await migrateFlatKeys(await requireServers());
  // Read the active id before the destructive write so a read failure here
  // still aborts with nothing changed.
  const active = await readKey(KEY_ACTIVE);
  const remaining = servers.filter((s) => s.id !== id);
  await writeServers(remaining);
  if (active === id) {
    if (remaining.length > 0) {
      await writeKey(KEY_ACTIVE, remaining[0]!.id);
    } else {
      await removeKey(KEY_ACTIVE);
    }
  }
}

/**
 * True when the cleartext-HTTP acknowledgement for this server is already on
 * file. This is the login gate's "may I skip the warning?" read: it is
 * persisted per server (next to the credentials), so it survives a restart.
 *
 * Fails closed — a keychain read failure answers `false`, which re-prompts
 * instead of silently skipping the acknowledgement.
 */
export async function hasInsecureAck(serverUrl: string, username: string): Promise<boolean> {
  try {
    const servers = await migrateFlatKeys(await requireServers());
    const id = makeServerId(serverUrl, username);
    return servers.find((s) => s.id === id)?.allowInsecure === true;
  } catch {
    return false;
  }
}

/**
 * Grant or revoke the cleartext-HTTP acknowledgement for one saved server —
 * the reversible side of the login gate, surfaced in Settings → Security so a
 * user can make the app ask again without signing out.
 *
 * Throws KeychainError without changing anything when the list cannot be
 * read (same read-before-write rule as every other mutation here).
 */
export async function setInsecureAck(id: string, value: boolean): Promise<void> {
  const servers = await migrateFlatKeys(await requireServers());
  const idx = servers.findIndex((s) => s.id === id);
  if (idx < 0) return;
  servers[idx] = { ...servers[idx]!, allowInsecure: value };
  await writeServers(servers);
  // Keep the legacy flat mirror in step when the acked server is active — it
  // is only read by the flat-key migration, but leaving it stale would make a
  // future reader disagree with servers[].
  const active = await readKey(KEY_ACTIVE);
  if (active === id) {
    if (value) await writeKey('allowInsecure', '1');
    else await removeKey('allowInsecure');
  }
}

/**
 * Loads credentials for the active server from secure storage.
 * Falls back to legacy flat keys (then migrates).
 * Returns null only when nothing is stored / no server is active; throws
 * KeychainError when secure storage could not be read at all.
 */
export async function loadCredentials(): Promise<LoadedCredentials | null> {
  const servers = await migrateFlatKeys(await requireServers());
  if (servers.length === 0) return null;

  const activeId = await readKey(KEY_ACTIVE);
  if (!activeId) return null;
  const active = servers.find((s) => s.id === activeId);
  if (!active) return null;

  if (active.serverUrl && active.username && active.token && active.salt) {
    return {
      serverUrl: active.serverUrl,
      username: active.username,
      token: active.token,
      salt: active.salt,
      // Restored across sessions: the HTTP acknowledgement is per server and
      // must survive an app restart so the shell can keep showing it.
      allowInsecure: active.allowInsecure === true,
    };
  }
  return null;
}

/**
 * Clears active credentials (sign out of current server only).
 * Other saved servers remain for quick switch.
 * Throws KeychainError without changing anything if the active id cannot be
 * read — AuthStore.logout degrades gracefully instead of failing sign-out.
 */
export async function clearCredentials(): Promise<void> {
  const activeId = await readKey(KEY_ACTIVE);
  if (activeId) {
    await removeServer(activeId);
  } else {
    await removeKey('serverUrl');
    await removeKey('username');
    await removeKey('token');
    await removeKey('salt');
    await removeKey('allowInsecure');
  }
  await removeKey(KEY_ACTIVE);
  await removeKey('allowInsecure');
}

/** Remove ALL saved servers (full wipe). */
export async function clearAllServers(): Promise<void> {
  await removeKey(KEY_SERVERS);
  await removeKey(KEY_ACTIVE);
  await removeKey('serverUrl');
  await removeKey('username');
  await removeKey('token');
  await removeKey('salt');
  await removeKey('allowInsecure');
}

/**
 * Updates the Tauri-side AuthConfig managed state.
 * Call after login (with credentials) and logout (with empty strings).
 */
export async function updateAuth(
  serverUrl: string,
  username: string,
  token: string,
  salt: string,
): Promise<void> {
  await invoke('update_auth', { serverUrl, username, token, salt });
}
