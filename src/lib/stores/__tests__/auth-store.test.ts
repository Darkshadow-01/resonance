import { describe, it, expect, vi, beforeEach } from 'vitest';
import { AuthStore, createAuthStore, type AuthDependencies } from '../auth.svelte';

function fakeDeps(overrides: Partial<AuthDependencies> = {}): AuthDependencies {
  return {
    loadCredentials: vi.fn().mockResolvedValue(null),
    clearCredentials: vi.fn().mockResolvedValue(undefined),
    updateAuth: vi.fn().mockResolvedValue(undefined),
    ...overrides,
  };
}

describe('AuthStore', () => {
  let deps: AuthDependencies;

  beforeEach(() => {
    deps = fakeDeps();
  });

  describe('construction', () => {
    it('does not call init automatically', () => {
      const store = new AuthStore(deps);
      expect(deps.loadCredentials).not.toHaveBeenCalled();
      expect(store.isInitialized).toBe(false);
    });

    it('starts unauthenticated', () => {
      const store = new AuthStore(deps);
      expect(store.isAuthenticated).toBe(false);
      expect(store.serverUrl).toBeNull();
      expect(store.username).toBeNull();
      expect(store.token).toBeNull();
      expect(store.salt).toBeNull();
    });
  });

  describe('isAuthenticated derivation', () => {
    it('is true when all fields are set', () => {
      const store = new AuthStore(deps);
      store.serverUrl = 'http://localhost';
      store.username = 'admin';
      store.token = 'tok';
      store.salt = 's';
      expect(store.isAuthenticated).toBe(true);
    });

    it('is false when token is missing', () => {
      const store = new AuthStore(deps);
      store.serverUrl = 'http://localhost';
      store.username = 'admin';
      store.salt = 's';
      expect(store.isAuthenticated).toBe(false);
    });

    it('is false when serverUrl is missing', () => {
      const store = new AuthStore(deps);
      store.username = 'admin';
      store.token = 'tok';
      store.salt = 's';
      expect(store.isAuthenticated).toBe(false);
    });
  });

  describe('init', () => {
    it('loads credentials and updates auth on success', async () => {
      deps.loadCredentials = vi.fn().mockResolvedValue({
        serverUrl: 'http://server',
        username: 'user',
        token: 'tok123',
        salt: 'salt1',
      });

      const store = new AuthStore(deps);
      await store.init();

      expect(store.isInitialized).toBe(true);
      expect(store.isAuthenticated).toBe(true);
      expect(store.serverUrl).toBe('http://server');
      expect(store.username).toBe('user');
      expect(store.token).toBe('tok123');
      expect(store.salt).toBe('salt1');
      expect(deps.updateAuth).toHaveBeenCalledWith('http://server', 'user', 'tok123', 'salt1');
    });

    it('sets isInitialized when credentials are null', async () => {
      deps.loadCredentials = vi.fn().mockResolvedValue(null);

      const store = new AuthStore(deps);
      await store.init();

      expect(store.isInitialized).toBe(true);
      expect(store.isAuthenticated).toBe(false);
      expect(deps.updateAuth).not.toHaveBeenCalled();
    });

    it('sets isInitialized when loadCredentials throws', async () => {
      deps.loadCredentials = vi.fn().mockRejectedValue(new Error('storage failed'));
      const consoleSpy = vi.spyOn(console, 'error').mockImplementation(() => {});

      const store = new AuthStore(deps);
      await store.init();

      expect(store.isInitialized).toBe(true);
      expect(store.isAuthenticated).toBe(false);
      expect(consoleSpy).toHaveBeenCalledWith('Failed to load credentials', 'storage failed');
      consoleSpy.mockRestore();
    });
  });

  describe('concurrent init', () => {
    it('does not call loadCredentials twice for concurrent calls', async () => {
      let resolveCreds!: (v: unknown) => void;
      deps.loadCredentials = vi.fn(
        () =>
          new Promise((resolve) => {
            resolveCreds = resolve as (v: unknown) => void;
          }),
      );

      const store = new AuthStore(deps);
      const p1 = store.init();
      const p2 = store.init();

      resolveCreds({
        serverUrl: 'http://s',
        username: 'u',
        token: 't',
        salt: 'sa',
      });
      await Promise.all([p1, p2]);

      expect(deps.loadCredentials).toHaveBeenCalledTimes(1);
      expect(store.isInitialized).toBe(true);
    });
  });

  describe('re-entrant init after logout', () => {
    it('re-initializes correctly after logout', async () => {
      deps.loadCredentials = vi.fn().mockResolvedValue({
        serverUrl: 'http://server',
        username: 'user',
        token: 'tok',
        salt: 'sa',
      });

      const store = new AuthStore(deps);
      await store.init();
      expect(store.isAuthenticated).toBe(true);

      await store.logout();
      expect(store.isAuthenticated).toBe(false);

      await store.init();
      expect(store.isAuthenticated).toBe(true);
    });
  });

  describe('logout', () => {
    it('clears credentials and resets auth state', async () => {
      deps.loadCredentials = vi.fn().mockResolvedValue({
        serverUrl: 'http://server',
        username: 'user',
        token: 'tok',
        salt: 'sa',
      });

      const store = new AuthStore(deps);
      await store.init();
      await store.logout();

      expect(deps.clearCredentials).toHaveBeenCalled();
      expect(deps.updateAuth).toHaveBeenCalledWith('', '', '', '');
      expect(store.serverUrl).toBeNull();
      expect(store.username).toBeNull();
      expect(store.token).toBeNull();
      expect(store.salt).toBeNull();
      expect(store.isAuthenticated).toBe(false);
    });
  });

  describe('createAuthStore', () => {
    it('returns an AuthStore instance', () => {
      const store = createAuthStore(deps);
      expect(store).toBeInstanceOf(AuthStore);
    });
  });
});
