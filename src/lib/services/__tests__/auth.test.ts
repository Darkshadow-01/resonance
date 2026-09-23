import { describe, it, expect, vi, beforeEach } from 'vitest';
import SparkMD5 from 'spark-md5';

const store = new Map<string, string>();

vi.mock('tauri-plugin-secure-storage-api', () => ({
  secureStorage: {
    setItem: vi.fn(async (key: string, value: string) => {
      store.set(key, value);
    }),
    getItem: vi.fn(async (key: string) => store.get(key) ?? null),
    removeItem: vi.fn(async (key: string) => {
      store.delete(key);
    }),
  },
}));

import {
  generateSalt,
  generateToken,
  saveCredentials,
  loadCredentials,
  clearCredentials,
  listServers,
  switchServer,
  removeServer,
  makeServerId,
} from '../auth';

beforeEach(() => {
  store.clear();
  vi.clearAllMocks();
});

describe('generateSalt', () => {
  it('returns a 16-character string', () => {
    expect(generateSalt()).toHaveLength(16);
  });

  it('only contains alphanumeric characters', () => {
    expect(generateSalt()).toMatch(/^[a-zA-Z0-9]+$/);
  });

  it('generates different salts on successive calls', () => {
    const salts = new Set(Array.from({ length: 50 }, () => generateSalt()));
    expect(salts.size).toBeGreaterThan(1);
  });

  it('always produces valid output across many calls', () => {
    for (let i = 0; i < 200; i++) {
      const salt = generateSalt();
      expect(salt).toHaveLength(16);
      expect(salt).toMatch(/^[a-zA-Z0-9]+$/);
    }
  });
});

describe('generateToken', () => {
  it('returns an MD5 hash of password + salt', () => {
    expect(generateToken('mysecret', 'abc123')).toBe(SparkMD5.hash('mysecretabc123'));
  });

  it('returns consistent results for same inputs', () => {
    expect(generateToken('pass', 'salt')).toBe(generateToken('pass', 'salt'));
  });

  it('returns different results for different passwords', () => {
    expect(generateToken('pass1', 'salt')).not.toBe(generateToken('pass2', 'salt'));
  });

  it('returns different results for different salts', () => {
    expect(generateToken('pass', 'salt1')).not.toBe(generateToken('pass', 'salt2'));
  });
});

describe('multi-server keychain', () => {
  it('saveCredentials stores servers JSON and sets active id', async () => {
    await saveCredentials('https://server.com', 'admin', 'tok123', 'salt456');

    const servers = JSON.parse(store.get('servers')!);
    expect(servers).toHaveLength(1);
    expect(servers[0]).toMatchObject({
      serverUrl: 'https://server.com',
      username: 'admin',
      token: 'tok123',
      salt: 'salt456',
    });
    expect(store.get('active_server_id')).toBe(servers[0].id);
    expect(store.has('serverUrl')).toBe(false);
  });

  it('saveCredentials upserts by server+user id', async () => {
    await saveCredentials('https://server.com', 'admin', 'tok1', 's1');
    await saveCredentials('https://server.com', 'admin', 'tok2', 's2');
    const servers = JSON.parse(store.get('servers')!);
    expect(servers).toHaveLength(1);
    expect(servers[0].token).toBe('tok2');
  });

  it('persists allowInsecure when HTTP was confirmed', async () => {
    await saveCredentials('http://192.168.1.10:4533', 'admin', 'tok', 's', true);
    expect(store.get('allowInsecure')).toBe('1');
  });

  it('removes allowInsecure for HTTPS save', async () => {
    await saveCredentials('http://192.168.1.10:4533', 'admin', 'tok', 's', true);
    await saveCredentials('https://server.com', 'admin', 'tok', 's', false);
    expect(store.has('allowInsecure')).toBe(false);
  });

  it('migrates legacy flat keys into servers[]', async () => {
    store.set('serverUrl', 'https://legacy.com');
    store.set('username', 'bob');
    store.set('token', 'tok');
    store.set('salt', 'slt');

    const creds = await loadCredentials();
    expect(creds).toEqual({
      serverUrl: 'https://legacy.com',
      username: 'bob',
      token: 'tok',
      salt: 'slt',
    });
    expect(store.has('serverUrl')).toBe(false);
    expect(store.has('servers')).toBe(true);
  });

  it('loadCredentials returns active server', async () => {
    await saveCredentials('https://a.com', 'alice', 't1', 's1');
    await saveCredentials('https://b.com', 'bob', 't2', 's2');
    // saveCredentials sets last saved active; switch to first
    const firstId = makeServerId('https://a.com', 'alice');
    const creds = await switchServer(firstId);
    expect(creds?.serverUrl).toBe('https://a.com');
    expect(await loadCredentials()).toMatchObject({ username: 'alice' });
  });

  it('loadCredentials returns null when no active id (after sign-out)', async () => {
    await saveCredentials('https://a.com', 'alice', 't1', 's1');
    await saveCredentials('https://b.com', 'bob', 't2', 's2');
    await clearCredentials();
    expect(await loadCredentials()).toBeNull();
  });

  it('loadCredentials returns null when empty', async () => {
    expect(await loadCredentials()).toBeNull();
  });

  it('listServers omits secrets', async () => {
    await saveCredentials('https://a.com', 'alice', 't1', 's1');
    const list = await listServers();
    expect(list).toHaveLength(1);
    expect(list[0]).not.toHaveProperty('token');
    expect(list[0]).not.toHaveProperty('salt');
    expect(list[0]).toMatchObject({ serverUrl: 'https://a.com', username: 'alice' });
  });

  it('switchServer returns null for unknown id', async () => {
    expect(await switchServer('nope')).toBeNull();
  });

  it('removeServer drops entry and reassigns active', async () => {
    await saveCredentials('https://a.com', 'alice', 't1', 's1');
    await saveCredentials('https://b.com', 'bob', 't2', 's2');
    const activeBefore = store.get('active_server_id')!;
    await removeServer(activeBefore);
    const servers = JSON.parse(store.get('servers')!);
    expect(servers).toHaveLength(1);
    expect(store.get('active_server_id')).not.toBe(activeBefore);
  });

  it('clearCredentials removes active server only', async () => {
    await saveCredentials('https://a.com', 'alice', 't1', 's1');
    await saveCredentials('https://b.com', 'bob', 't2', 's2');
    await clearCredentials();
    const servers = JSON.parse(store.get('servers')!);
    expect(servers).toHaveLength(1);
    expect(store.has('active_server_id')).toBe(false);
  });
});
