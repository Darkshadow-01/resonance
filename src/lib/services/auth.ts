import { invoke } from '@tauri-apps/api/core';
import { secureStorage } from 'tauri-plugin-secure-storage-api';
import SparkMD5 from 'spark-md5';

export interface AuthState {
  serverUrl: string | null;
  username: string | null;
  isAuthenticated: boolean;
}

/**
 * Generates a random 6-character salt for Subsonic token auth.
 * Uses the Web Crypto API (crypto.getRandomValues) for cryptographic randomness,
 * not Math.random() which is predictable.
 */
export function generateSalt(): string {
  const chars = 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789';
  const array = new Uint8Array(6);
  crypto.getRandomValues(array);
  return Array.from(array, (byte) => chars[byte % chars.length]).join('');
}

/**
 * Generates an MD5 token given a password and salt.
 */
export function generateToken(password: string, salt: string): string {
  return SparkMD5.hash(password + salt);
}

/**
 * Saves credentials securely. We do not store the raw password.
 */
export async function saveCredentials(
  serverUrl: string,
  username: string,
  token: string,
  salt: string,
): Promise<void> {
  await secureStorage.setItem('serverUrl', serverUrl);
  await secureStorage.setItem('username', username);
  await secureStorage.setItem('token', token);
  await secureStorage.setItem('salt', salt);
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
