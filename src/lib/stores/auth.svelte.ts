export interface AuthDependencies {
  loadCredentials(): Promise<{
    serverUrl: string;
    username: string;
    token: string;
    salt: string;
  } | null>;
  clearCredentials(): Promise<void>;
  updateAuth(serverUrl: string, username: string, token: string, salt: string): Promise<void>;
}

export class AuthStore {
  serverUrl: string | null = $state(null);
  username: string | null = $state(null);
  token: string | null = $state(null);
  salt: string | null = $state(null);
  isAuthenticated: boolean = $derived(!!this.token && !!this.serverUrl && !!this.username);
  isInitialized: boolean = $state(false);

  private deps: AuthDependencies;
  private initPromise: Promise<void> | null = null;

  constructor(deps: AuthDependencies) {
    this.deps = deps;
  }

  async init(): Promise<void> {
    if (this.initPromise) return this.initPromise;
    this.initPromise = this._doInit();
    return this.initPromise;
  }

  private async _doInit(): Promise<void> {
    try {
      const creds = await this.deps.loadCredentials();
      if (creds) {
        this.serverUrl = creds.serverUrl;
        this.username = creds.username;
        this.token = creds.token;
        this.salt = creds.salt;
        await this.deps.updateAuth(creds.serverUrl, creds.username, creds.token, creds.salt);
      }
    } catch (e: unknown) {
      console.error('Failed to load credentials', e instanceof Error ? e.message : e);
    } finally {
      this.isInitialized = true;
      this.initPromise = null;
    }
  }

  async logout(): Promise<void> {
    await this.deps.clearCredentials();
    this.serverUrl = null;
    this.username = null;
    this.token = null;
    this.salt = null;
    await this.deps.updateAuth('', '', '', '');
  }
}

export function createAuthStore(deps: AuthDependencies): AuthStore {
  return new AuthStore(deps);
}

import { loadCredentials, clearCredentials, updateAuth } from '../services/auth';

const productionAuthDependencies: AuthDependencies = {
  loadCredentials,
  clearCredentials,
  updateAuth,
};

export const auth = createAuthStore(productionAuthDependencies);
