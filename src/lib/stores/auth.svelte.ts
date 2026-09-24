import {
  loadCredentials,
  clearCredentials,
  updateAuth,
  listServers,
  switchServer,
  removeServer as removeServerFromKeychain,
  type ServerSummary,
} from '../services/auth';
import { redactAuthInText } from '../utils/redact';

export interface AuthDependencies {
  loadCredentials(): Promise<{
    serverUrl: string;
    username: string;
    token: string;
    salt: string;
  } | null>;
  clearCredentials(): Promise<void>;
  updateAuth(serverUrl: string, username: string, token: string, salt: string): Promise<void>;
  listServers?(): Promise<ServerSummary[]>;
  switchServer?(id: string): Promise<{
    serverUrl: string;
    username: string;
    token: string;
    salt: string;
  } | null>;
  removeServer?(id: string): Promise<void>;
}

export class AuthStore {
  serverUrl: string | null = $state(null);
  username: string | null = $state(null);
  token: string | null = $state(null);
  salt: string | null = $state(null);
  isAuthenticated: boolean = $derived(!!this.token && !!this.serverUrl && !!this.username);
  isInitialized: boolean = $state(false);
  servers: ServerSummary[] = $state([]);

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
      await this.refreshServers();
    } catch (e: unknown) {
      console.error(
        'Failed to load credentials',
        e instanceof Error ? redactAuthInText(e.message) : redactAuthInText(String(e)),
      );
    } finally {
      this.isInitialized = true;
      this.initPromise = null;
    }
  }

  async refreshServers(): Promise<void> {
    if (!this.deps.listServers) return;
    try {
      this.servers = await this.deps.listServers();
    } catch {
      this.servers = [];
    }
  }

  async switchTo(id: string): Promise<boolean> {
    if (!this.deps.switchServer) return false;
    const creds = await this.deps.switchServer(id);
    if (!creds) return false;
    this.serverUrl = creds.serverUrl;
    this.username = creds.username;
    this.token = creds.token;
    this.salt = creds.salt;
    await this.deps.updateAuth(creds.serverUrl, creds.username, creds.token, creds.salt);
    await this.refreshServers();
    return true;
  }

  async removeServer(id: string): Promise<void> {
    if (this.deps.removeServer) await this.deps.removeServer(id);
    await this.refreshServers();
    const stillActive = this.servers.some(
      (s) => s.serverUrl === this.serverUrl && s.username === this.username,
    );
    if (!stillActive && this.token) {
      this.serverUrl = null;
      this.username = null;
      this.token = null;
      this.salt = null;
      await this.deps.updateAuth('', '', '', '');
    }
  }

  async logout(): Promise<void> {
    await this.deps.clearCredentials();
    this.serverUrl = null;
    this.username = null;
    this.token = null;
    this.salt = null;
    await this.deps.updateAuth('', '', '', '');
    await this.refreshServers();
  }
}

export const auth = new AuthStore({
  loadCredentials,
  clearCredentials,
  updateAuth,
  listServers,
  switchServer,
  removeServer: removeServerFromKeychain,
});
