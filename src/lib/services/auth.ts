import { invoke } from '@tauri-apps/api/core';
import { secureStorage } from 'tauri-plugin-secure-storage-api';
import SparkMD5 from 'spark-md5';

const SALT_CHARS = 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789';
const SALT_LENGTH = 16;

const KEY_SERVERS = 'servers';
const KEY_ACTIVE = 'active_server_id';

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

/**
 * Generates an MD5 token given a password and salt.
 */
export function generateToken(password: string, salt: string): string {
  return SparkMD5.hash(password + salt);
}

export function makeServerId(serverUrl: string, username: string): string {
  return `${serverUrl.replace(/\/$/, '')}::${username}`.toLowerCase();
}

async function readServers(): Promise<StoredServer[]> {
  try {
    const raw = await secureStorage.getItem(KEY_SERVERS);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(
      (s): s is StoredServer =>
        !!s &&
        typeof s === 'object' &&
        typeof (s as StoredServer).id === 'string' &&
        typeof (s as StoredServer).serverUrl === 'string' &&
        typeof (s as StoredServer).username === 'string' &&
        typeof (s as StoredServer).token === 'string' &&
        typeof (s as StoredServer).salt === 'string',
    );
  } catch {
    return [];
  }
}

async function writeServers(servers: StoredServer[]): Promise<void> {
  await secureStorage.setItem(KEY_SERVERS, JSON.stringify(servers));
}

/** One-time migrate flat keys into servers[] if present. */
async function migrateFlatKeys(servers: StoredServer[]): Promise<StoredServer[]> {
  if (servers.length > 0) return servers;
  const serverUrl = await secureStorage.getItem('serverUrl');
  const username = await secureStorage.getItem('username');
  const token = await secureStorage.getItem('token');
  const salt = await secureStorage.getItem('salt');
  if (serverUrl && username && token && salt) {
    const allowInsecure = (await secureStorage.getItem('allowInsecure')) === '1';
    const entry: StoredServer = {
      id: makeServerId(serverUrl, username),
      serverUrl,
      username,
      token,
      salt,
      allowInsecure,
    };
    await writeServers([entry]);
    await secureStorage.setItem(KEY_ACTIVE, entry.id);
    // Remove legacy flat keys
    for (const k of ['serverUrl', 'username', 'token', 'salt', 'allowInsecure']) {
      await secureStorage.removeItem(k);
    }
    return [entry];
  }
  return servers;
}

/**
 * Saves or updates a server in the multi-server keychain and sets it active.
 * We do not store the raw password.
 * `allowInsecure` is only written when the user confirmed HTTP (cleartext) login.
 */
export async function saveCredentials(
  serverUrl: string,
  username: string,
  token: string,
  salt: string,
  allowInsecure = false,
): Promise<void> {
  let servers = await readServers();
  servers = await migrateFlatKeys(servers);
  const id = makeServerId(serverUrl, username);
  const entry: StoredServer = { id, serverUrl, username, token, salt, allowInsecure };
  const idx = servers.findIndex((s) => s.id === id);
  if (idx >= 0) servers[idx] = entry;
  else servers.push(entry);
  await writeServers(servers);
  await secureStorage.setItem(KEY_ACTIVE, id);
  if (allowInsecure) {
    await secureStorage.setItem('allowInsecure', '1');
  } else {
    await secureStorage.removeItem('allowInsecure');
  }
}

/** List saved servers without secrets. */
export async function listServers(): Promise<ServerSummary[]> {
  let servers = await readServers();
  servers = await migrateFlatKeys(servers);
  return servers.map((s) => ({ id: s.id, serverUrl: s.serverUrl, username: s.username }));
}

/** Activate a saved server. Returns credentials for updateAuth. */
export async function switchServer(id: string): Promise<{
  serverUrl: string;
  username: string;
  token: string;
  salt: string;
} | null> {
  let servers = await readServers();
  servers = await migrateFlatKeys(servers);
  const found = servers.find((s) => s.id === id);
  if (!found) return null;
  await secureStorage.setItem(KEY_ACTIVE, id);
  if (found.allowInsecure) {
    await secureStorage.setItem('allowInsecure', '1');
  } else {
    await secureStorage.removeItem('allowInsecure');
  }
  return {
    serverUrl: found.serverUrl,
    username: found.username,
    token: found.token,
    salt: found.salt,
  };
}

/** Remove one server from the keychain. Clears active if it was active. */
export async function removeServer(id: string): Promise<void> {
  let servers = await readServers();
  servers = await migrateFlatKeys(servers);
  servers = servers.filter((s) => s.id !== id);
  await writeServers(servers);
  const active = await secureStorage.getItem(KEY_ACTIVE);
  if (active === id) {
    if (servers.length > 0) {
      await secureStorage.setItem(KEY_ACTIVE, servers[0]!.id);
    } else {
      await secureStorage.removeItem(KEY_ACTIVE);
    }
  }
}

/**
 * Loads credentials for the active server from secure storage.
 * Falls back to legacy flat keys (then migrates).
 */
export async function loadCredentials() {
  let servers = await readServers();
  servers = await migrateFlatKeys(servers);
  if (servers.length === 0) return null;

  const activeId = await secureStorage.getItem(KEY_ACTIVE);
  if (!activeId) return null;
  const active = servers.find((s) => s.id === activeId);
  if (!active) return null;

  if (active.serverUrl && active.username && active.token && active.salt) {
    return {
      serverUrl: active.serverUrl,
      username: active.username,
      token: active.token,
      salt: active.salt,
    };
  }
  return null;
}

/**
 * Clears active credentials (sign out of current server only).
 * Other saved servers remain for quick switch.
 */
export async function clearCredentials(): Promise<void> {
  const activeId = await secureStorage.getItem(KEY_ACTIVE);
  if (activeId) {
    await removeServer(activeId);
  } else {
    await secureStorage.removeItem('serverUrl');
    await secureStorage.removeItem('username');
    await secureStorage.removeItem('token');
    await secureStorage.removeItem('salt');
    await secureStorage.removeItem('allowInsecure');
  }
  await secureStorage.removeItem(KEY_ACTIVE);
  await secureStorage.removeItem('allowInsecure');
}

/** Remove ALL saved servers (full wipe). */
export async function clearAllServers(): Promise<void> {
  await secureStorage.removeItem(KEY_SERVERS);
  await secureStorage.removeItem(KEY_ACTIVE);
  await secureStorage.removeItem('serverUrl');
  await secureStorage.removeItem('username');
  await secureStorage.removeItem('token');
  await secureStorage.removeItem('salt');
  await secureStorage.removeItem('allowInsecure');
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
