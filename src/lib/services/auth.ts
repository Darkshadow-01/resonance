import { invoke } from '@tauri-apps/api/core';
import { secureStorage } from 'tauri-plugin-secure-storage-api';
import SparkMD5 from 'spark-md5';

const SALT_CHARS = 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789';
const SALT_LENGTH = 16;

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

/**
 * Saves credentials securely. We do not store the raw password.
 * `allowInsecure` is only written when the user confirmed HTTP (cleartext) login.
 */
export async function saveCredentials(
  serverUrl: string,
  username: string,
  token: string,
  salt: string,
  allowInsecure = false,
): Promise<void> {
  await secureStorage.setItem('serverUrl', serverUrl);
  await secureStorage.setItem('username', username);
  await secureStorage.setItem('token', token);
  await secureStorage.setItem('salt', salt);
  if (allowInsecure) {
    await secureStorage.setItem('allowInsecure', '1');
  } else {
    await secureStorage.removeItem('allowInsecure');
  }
}

/**
 * Loads credentials from secure storage.
 */
export async function loadCredentials() {
  const serverUrl = await secureStorage.getItem('serverUrl');
  const username = await secureStorage.getItem('username');
  const token = await secureStorage.getItem('token');
  const salt = await secureStorage.getItem('salt');

  if (serverUrl && username && token && salt) {
    return { serverUrl, username, token, salt };
  }
  return null;
}

/**
 * Clears saved credentials.
 */
export async function clearCredentials(): Promise<void> {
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
