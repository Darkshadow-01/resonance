import { invoke } from '@tauri-apps/api/core';
import { secureStorage } from 'tauri-plugin-secure-storage-api';
import { isAndroidRuntime } from '../navigation/platform';
import { assertNever } from '../types/exhaustive';

/**
 * Discriminated union selecting the active secret-storage backend per host OS.
 *
 * - `desktop-secure-storage`: desktop & browser web-shim (`tauri-plugin-secure-storage` =1.5.0)
 * - `android-keystore`: Android hardware-backed `AndroidKeyStore` AES-256-GCM plugin (`Ticket 49`)
 */
export type AuthVaultBackend =
  { readonly kind: 'android-keystore' } | { readonly kind: 'desktop-secure-storage' };

export interface AuthVaultStorage {
  readonly backend: AuthVaultBackend;
  getItem(key: string): Promise<string | null>;
  setItem(key: string, value: string): Promise<void>;
  removeItem(key: string): Promise<void>;
  isAvailable(): Promise<boolean>;
}

export interface AuthVaultDeps {
  readonly isAndroid?: () => boolean;
  readonly invokeCmd?: <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
  readonly desktopStorage?: {
    getItem(key: string): Promise<string | null>;
    setItem(key: string, value: string): Promise<void>;
    removeItem(key: string): Promise<void>;
  };
}

export function resolveAuthVaultBackend(isAndroid: boolean): AuthVaultBackend {
  return isAndroid ? { kind: 'android-keystore' } : { kind: 'desktop-secure-storage' };
}

export function createAuthVaultStorage(deps: AuthVaultDeps = {}): AuthVaultStorage {
  const detectAndroid = deps.isAndroid ?? isAndroidRuntime;
  const runInvoke = deps.invokeCmd ?? invoke;
  const desktop = deps.desktopStorage ?? secureStorage;

  const getBackend = (): AuthVaultBackend => resolveAuthVaultBackend(detectAndroid());

  return {
    get backend(): AuthVaultBackend {
      return getBackend();
    },

    async isAvailable(): Promise<boolean> {
      const backend = getBackend();
      switch (backend.kind) {
        case 'android-keystore': {
          const res = await runInvoke<{ available?: boolean }>('plugin:android-vault|is_available');
          return res?.available === true;
        }
        case 'desktop-secure-storage':
          return true;
        default:
          return assertNever(backend);
      }
    },

    async getItem(key: string): Promise<string | null> {
      const backend = getBackend();
      switch (backend.kind) {
        case 'android-keystore': {
          const res = await runInvoke<{ value?: string | null }>('plugin:android-vault|get_item', {
            key,
          });
          return typeof res?.value === 'string' ? res.value : null;
        }
        case 'desktop-secure-storage':
          return await desktop.getItem(key);
        default:
          return assertNever(backend);
      }
    },

    async setItem(key: string, value: string): Promise<void> {
      const backend = getBackend();
      switch (backend.kind) {
        case 'android-keystore':
          await runInvoke('plugin:android-vault|set_item', { key, value });
          return;
        case 'desktop-secure-storage':
          await desktop.setItem(key, value);
          return;
        default:
          return assertNever(backend);
      }
    },

    async removeItem(key: string): Promise<void> {
      const backend = getBackend();
      switch (backend.kind) {
        case 'android-keystore':
          await runInvoke('plugin:android-vault|remove_item', { key });
          return;
        case 'desktop-secure-storage':
          await desktop.removeItem(key);
          return;
        default:
          return assertNever(backend);
      }
    },
  };
}

export const authVault: AuthVaultStorage = createAuthVaultStorage();
