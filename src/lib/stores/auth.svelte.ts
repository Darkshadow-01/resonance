import {
  loadCredentials,
  clearCredentials,
  updateAuth,
  listServers,
  switchServer,
  removeServer as removeServerFromKeychain,
  isHttpUrl,
  KeychainError,
  type LoadedCredentials,
  type ServerSummary,
} from '../services/auth';
import { sanitizeErrorMessage } from '../utils/redact';

export interface AuthDependencies {
  loadCredentials(): Promise<LoadedCredentials | null>;
  clearCredentials(): Promise<void>;
  updateAuth(serverUrl: string, username: string, token: string, salt: string): Promise<void>;
  listServers?(): Promise<ServerSummary[]>;
  switchServer?(id: string): Promise<LoadedCredentials | null>;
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
  /**
   * Persistent, user-facing warning about a secure-storage failure (set when
   * saved servers could not be read/cleared). null = keychain healthy.
   * Never renders credential material — messages come from KeychainError's
   * static, safe strings.
   */
  keychainWarning: string | null = $state(null);
  /**
   * The user confirmed a cleartext (HTTP) login for the active server; stored
   * per server in the keychain and restored on init / server switch.
   */
  allowInsecure: boolean = $state(false);
  /**
   * Shell-facing security signal: the active connection is cleartext HTTP.
   *
   * True when the stored acknowledgement exists *or* the active server URL is
   * itself `http://` — the indicator must not depend on a single flag a
   * migration or a bug could forget. Rendered by the sidebar / bottom-nav
   * security indicator; never true for an HTTPS server.
   */
  isInsecureConnection: boolean = $derived(this.allowInsecure || isHttpUrl(this.serverUrl ?? ''));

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
        this.allowInsecure = creds.allowInsecure === true;
        await this.deps.updateAuth(creds.serverUrl, creds.username, creds.token, creds.salt);
      } else {
        this.allowInsecure = false;
      }
      await this.refreshServers();
    } catch (e: unknown) {
      console.error('Failed to load credentials', sanitizeErrorMessage(e));
      // A keychain read failure at startup must be visible to the user, not
      // silently rendered as "you have no saved servers".
      if (e instanceof KeychainError) this.keychainWarning = e.message;
    } finally {
      this.isInitialized = true;
      this.initPromise = null;
    }
  }

  /**
   * Refresh the saved-server list. On failure the last known list is kept —
   * a keychain read error must never be rendered as an empty list — and a
   * persistent warning is surfaced instead.
   */
  async refreshServers(): Promise<void> {
    if (!this.deps.listServers) return;
    try {
      this.servers = await this.deps.listServers();
      this.keychainWarning = null;
    } catch (e: unknown) {
      this.keychainWarning =
        e instanceof KeychainError
          ? e.message
          : 'Saved servers could not be loaded from the system keychain.';
      console.error('Failed to refresh saved servers', sanitizeErrorMessage(e));
    }
  }

  /**
   * Surface a persistent warning for typed keychain failures reaching the UI
   * through call sites that render their own inline error (settings page).
   */
  private noteKeychainError(e: unknown): void {
    if (e instanceof KeychainError) this.keychainWarning = e.message;
  }

  async switchTo(id: string): Promise<boolean> {
    if (!this.deps.switchServer) return false;
    const creds = await this.deps.switchServer(id).catch((e: unknown) => {
      this.noteKeychainError(e);
      throw e;
    });
    if (!creds) return false;
    this.serverUrl = creds.serverUrl;
    this.username = creds.username;
    this.token = creds.token;
    this.salt = creds.salt;
    this.allowInsecure = creds.allowInsecure === true;
    await this.deps.updateAuth(creds.serverUrl, creds.username, creds.token, creds.salt);
    await this.refreshServers();
    return true;
  }

  async removeServer(id: string): Promise<void> {
    if (this.deps.removeServer) {
      try {
        await this.deps.removeServer(id);
      } catch (e: unknown) {
        // Refused destructive write: keep the current list and surface why.
        this.noteKeychainError(e);
        throw e;
      }
    }
    await this.refreshServers();
    const stillActive = this.servers.some(
      (s) => s.serverUrl === this.serverUrl && s.username === this.username,
    );
    if (!stillActive && this.token) {
      this.serverUrl = null;
      this.username = null;
      this.token = null;
      this.salt = null;
      this.allowInsecure = false;
      await this.deps.updateAuth('', '', '', '');
    }
  }

  /**
   * Sign out of the current session. A keychain failure while clearing
   * stored credentials must not brick sign-out: the in-memory session is
   * always cleared and the failure is surfaced as a persistent warning.
   */
  async logout(): Promise<void> {
    let clearWarning: string | null = null;
    try {
      await this.deps.clearCredentials();
    } catch (e: unknown) {
      clearWarning =
        e instanceof KeychainError
          ? e.message
          : 'Sign-out could not update the system keychain — saved servers were left unchanged.';
      console.error('Failed to clear credentials on sign-out', sanitizeErrorMessage(e));
    }
    this.serverUrl = null;
    this.username = null;
    this.token = null;
    this.salt = null;
    // Session-scoped: even when the keychain clear failed (server + flag may
    // still be saved), the in-memory session is gone, so is the indicator.
    this.allowInsecure = false;
    await this.deps.updateAuth('', '', '', '');
    await this.refreshServers();
    // Re-apply after refresh: a healthy list refresh must not mask a failed
    // keychain clear (e.g. write failed while reads still work).
    if (clearWarning) this.keychainWarning = clearWarning;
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
