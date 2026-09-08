import { loadCredentials, clearCredentials, updateAuth } from '../services/auth';

export class AuthStore {
  serverUrl: string | null = $state(null);
  username: string | null = $state(null);
  token: string | null = $state(null);
  salt: string | null = $state(null);
  isAuthenticated: boolean = $derived(!!this.token && !!this.serverUrl && !!this.username);

  isInitialized: boolean = $state(false);

  constructor() {
    this.init();
  }

  async init() {
    try {
      const creds = await loadCredentials();
      if (creds) {
        this.serverUrl = creds.serverUrl;
        this.username = creds.username;
        this.token = creds.token;
        this.salt = creds.salt;
        await updateAuth(creds.serverUrl, creds.username, creds.token, creds.salt);
      }
    } catch (e: unknown) {
      console.error('Failed to load credentials', e instanceof Error ? e.message : e);
    } finally {
      this.isInitialized = true;
    }
  }

  async logout() {
    await clearCredentials();
    this.serverUrl = null;
    this.username = null;
    this.token = null;
    this.salt = null;
    await updateAuth('', '', '', '');
  }
}

// Global singleton instance
export const auth = new AuthStore();
