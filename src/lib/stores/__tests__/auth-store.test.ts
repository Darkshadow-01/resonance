import { describe, it, expect, vi, beforeEach } from 'vitest';
import { AuthStore, type AuthDependencies } from '../auth.svelte';
import { KeychainError } from '../../services/auth';

function fakeDeps(overrides: Partial<AuthDependencies> = {}): AuthDependencies {
  return {
    loadCredentials: vi.fn().mockResolvedValue(null),
    clearCredentials: vi.fn().mockResolvedValue(undefined),
    updateAuth: vi.fn().mockResolvedValue(undefined),
    listServers: vi.fn().mockResolvedValue([]),
    switchServer: vi.fn().mockResolvedValue(null),
    removeServer: vi.fn().mockResolvedValue(undefined),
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

  describe('multi-server', () => {
    it('refreshServers loads server list on init', async () => {
      deps.listServers = vi.fn().mockResolvedValue([
        { id: 'a', serverUrl: 'https://a.com', username: 'alice' },
        { id: 'b', serverUrl: 'https://b.com', username: 'bob' },
      ]);
      const store = new AuthStore(deps);
      await store.init();
      expect(store.servers).toHaveLength(2);
    });

    it('switchTo updates credentials and calls updateAuth', async () => {
      deps.switchServer = vi.fn().mockResolvedValue({
        serverUrl: 'https://b.com',
        username: 'bob',
        token: 't2',
        salt: 's2',
      });
      deps.listServers = vi.fn().mockResolvedValue([]);
      const store = new AuthStore(deps);
      const ok = await store.switchTo('b');
      expect(ok).toBe(true);
      expect(store.isAuthenticated).toBe(true);
      expect(store.serverUrl).toBe('https://b.com');
      expect(deps.updateAuth).toHaveBeenCalledWith('https://b.com', 'bob', 't2', 's2');
    });

    it('switchTo returns false when switchServer returns null', async () => {
      deps.switchServer = vi.fn().mockResolvedValue(null);
      const store = new AuthStore(deps);
      expect(await store.switchTo('missing')).toBe(false);
      expect(store.isAuthenticated).toBe(false);
    });

    it('removeServer drops inactive entry without clearing session', async () => {
      deps.loadCredentials = vi.fn().mockResolvedValue({
        serverUrl: 'https://a.com',
        username: 'alice',
        token: 't1',
        salt: 's1',
      });
      deps.listServers = vi
        .fn()
        .mockResolvedValueOnce([])
        .mockResolvedValueOnce([{ id: 'a', serverUrl: 'https://a.com', username: 'alice' }])
        .mockResolvedValueOnce([{ id: 'a', serverUrl: 'https://a.com', username: 'alice' }]);
      const store = new AuthStore(deps);
      await store.init();
      await store.removeServer('b');
      expect(store.isAuthenticated).toBe(true);
      expect(deps.removeServer).toHaveBeenCalledWith('b');
    });

    it('removeServer of active entry clears session', async () => {
      deps.loadCredentials = vi.fn().mockResolvedValue({
        serverUrl: 'https://a.com',
        username: 'alice',
        token: 't1',
        salt: 's1',
      });
      deps.listServers = vi.fn().mockResolvedValueOnce([]).mockResolvedValue([]);
      const store = new AuthStore(deps);
      await store.init();
      await store.removeServer('a');
      expect(store.isAuthenticated).toBe(false);
      expect(deps.updateAuth).toHaveBeenLastCalledWith('', '', '', '');
    });
  });

  describe('keychain failure surfacing', () => {
    it('refreshServers keeps the last known list on failure instead of collapsing to []', async () => {
      const consoleSpy = vi.spyOn(console, 'error').mockImplementation(() => {});
      deps.listServers = vi
        .fn()
        .mockResolvedValueOnce([
          { id: 'a', serverUrl: 'https://a.example', username: 'alice' },
          { id: 'b', serverUrl: 'https://b.example', username: 'bob' },
        ])
        .mockRejectedValueOnce(new KeychainError('read', 'read failed message'));

      const store = new AuthStore(deps);
      await store.init();
      expect(store.servers).toHaveLength(2);
      expect(store.keychainWarning).toBeNull();

      await store.refreshServers();

      expect(store.servers).toHaveLength(2); // NOT wiped by the failure
      expect(store.keychainWarning).toBe('read failed message');
      consoleSpy.mockRestore();
    });

    it('clears keychainWarning after a later successful refresh', async () => {
      const consoleSpy = vi.spyOn(console, 'error').mockImplementation(() => {});
      deps.listServers = vi
        .fn()
        .mockRejectedValueOnce(new KeychainError('read', 'read failed message'))
        .mockResolvedValueOnce([{ id: 'a', serverUrl: 'https://a.example', username: 'alice' }]);

      const store = new AuthStore(deps);
      await store.refreshServers();
      expect(store.keychainWarning).toBe('read failed message');

      await store.refreshServers();
      expect(store.keychainWarning).toBeNull();
      expect(store.servers).toHaveLength(1);
      consoleSpy.mockRestore();
    });

    it('init surfaces a keychain read failure as a warning, not as "no saved servers"', async () => {
      const consoleSpy = vi.spyOn(console, 'error').mockImplementation(() => {});
      deps.loadCredentials = vi
        .fn()
        .mockRejectedValue(new KeychainError('read', 'read failed message'));

      const store = new AuthStore(deps);
      await store.init();

      expect(store.isInitialized).toBe(true);
      expect(store.isAuthenticated).toBe(false);
      expect(store.keychainWarning).toBe('read failed message');
      expect(deps.listServers).not.toHaveBeenCalled();
      consoleSpy.mockRestore();
    });

    it('logout clears the session even when the keychain clear fails, and warns', async () => {
      const consoleSpy = vi.spyOn(console, 'error').mockImplementation(() => {});
      deps.loadCredentials = vi.fn().mockResolvedValue({
        serverUrl: 'https://server',
        username: 'user',
        token: 'tok',
        salt: 'sa',
      });
      deps.clearCredentials = vi
        .fn()
        .mockRejectedValue(new KeychainError('read', 'clear failed message'));
      deps.listServers = vi
        .fn()
        .mockResolvedValue([{ id: 'a', serverUrl: 'https://server', username: 'user' }]);

      const store = new AuthStore(deps);
      await store.init();
      expect(store.isAuthenticated).toBe(true);

      await store.logout(); // must not throw

      expect(store.isAuthenticated).toBe(false);
      expect(store.serverUrl).toBeNull();
      expect(deps.updateAuth).toHaveBeenLastCalledWith('', '', '', '');
      expect(store.keychainWarning).toBe('clear failed message');
      consoleSpy.mockRestore();
    });

    it('a refused removeServer keeps the list and surfaces the warning', async () => {
      deps.listServers = vi.fn().mockResolvedValue([
        { id: 'a', serverUrl: 'https://a.example', username: 'alice' },
        { id: 'b', serverUrl: 'https://b.example', username: 'bob' },
      ]);
      deps.removeServer = vi
        .fn()
        .mockRejectedValue(new KeychainError('read', 'read failed message'));

      const store = new AuthStore(deps);
      await store.refreshServers();
      expect(store.servers).toHaveLength(2);

      await expect(store.removeServer('a')).rejects.toBeInstanceOf(KeychainError);

      expect(store.servers).toHaveLength(2);
      expect(store.keychainWarning).toBe('read failed message');
      expect(deps.updateAuth).not.toHaveBeenCalled();
    });

    it('a failed switchServer surfaces the warning and leaves the session untouched', async () => {
      deps.switchServer = vi
        .fn()
        .mockRejectedValue(new KeychainError('read', 'read failed message'));

      const store = new AuthStore(deps);
      await expect(store.switchTo('b')).rejects.toBeInstanceOf(KeychainError);

      expect(store.keychainWarning).toBe('read failed message');
      expect(store.isAuthenticated).toBe(false);
    });
  });

  describe('insecure connection indicator state', () => {
    it('restores the HTTP acknowledgement from saved credentials on init', async () => {
      deps.loadCredentials = vi.fn().mockResolvedValue({
        serverUrl: 'http://192.168.1.10:4533',
        username: 'user',
        token: 'tok',
        salt: 'sa',
        allowInsecure: true,
      });

      const store = new AuthStore(deps);
      await store.init();

      expect(store.allowInsecure).toBe(true);
      expect(store.isInsecureConnection).toBe(true);
    });

    it('trips the indicator from the http:// scheme alone, even without the flag', async () => {
      // Belt and braces: a stored server whose URL is cleartext must show the
      // indicator even if a migration or a bug lost the acknowledgement flag.
      deps.loadCredentials = vi.fn().mockResolvedValue({
        serverUrl: 'http://192.168.1.10:4533',
        username: 'user',
        token: 'tok',
        salt: 'sa',
        allowInsecure: false,
      });

      const store = new AuthStore(deps);
      await store.init();

      expect(store.allowInsecure).toBe(false);
      expect(store.isInsecureConnection).toBe(true);
    });

    it('stays off for an HTTPS server with no acknowledgement', async () => {
      deps.loadCredentials = vi.fn().mockResolvedValue({
        serverUrl: 'https://music.example.com',
        username: 'user',
        token: 'tok',
        salt: 'sa',
        allowInsecure: false,
      });

      const store = new AuthStore(deps);
      await store.init();

      expect(store.isInsecureConnection).toBe(false);
    });

    it('is off before init and when there are no credentials', async () => {
      deps.loadCredentials = vi.fn().mockResolvedValue(null);
      const store = new AuthStore(deps);
      expect(store.isInsecureConnection).toBe(false);
      await store.init();
      expect(store.allowInsecure).toBe(false);
      expect(store.isInsecureConnection).toBe(false);
    });

    it('switchTo carries the newly active server’s acknowledgement', async () => {
      deps.switchServer = vi.fn().mockResolvedValue({
        serverUrl: 'http://192.168.1.10:4533',
        username: 'lan',
        token: 't2',
        salt: 's2',
        allowInsecure: true,
      });
      deps.listServers = vi.fn().mockResolvedValue([]);

      const store = new AuthStore(deps);
      expect(await store.switchTo('lan')).toBe(true);

      expect(store.allowInsecure).toBe(true);
      expect(store.isInsecureConnection).toBe(true);
    });

    it('logout clears the in-session indicator (even if the keychain kept the flag)', async () => {
      deps.loadCredentials = vi.fn().mockResolvedValue({
        serverUrl: 'http://192.168.1.10:4533',
        username: 'user',
        token: 'tok',
        salt: 'sa',
        allowInsecure: true,
      });
      deps.clearCredentials = vi
        .fn()
        .mockRejectedValue(new KeychainError('write', 'clear failed message'));

      const store = new AuthStore(deps);
      await store.init();
      expect(store.isInsecureConnection).toBe(true);

      await store.logout(); // must not throw

      expect(store.allowInsecure).toBe(false);
      expect(store.isInsecureConnection).toBe(false);
      expect(store.keychainWarning).toBe('clear failed message');
    });
  });
});
