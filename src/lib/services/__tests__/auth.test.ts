import { describe, it, expect, vi, beforeEach } from 'vitest';
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const store = new Map<string, string>();
const { androidKeystoreBacking, mockInvoke } = vi.hoisted(() => {
  const androidKeystoreBacking = new Map<string, string>();
  const mockInvoke = vi.fn(async (cmd: string, args?: { key?: string; value?: string }) => {
    if (cmd === 'plugin:android-keystore|get_item') {
      return androidKeystoreBacking.get(args?.key ?? '') ?? null;
    }
    if (cmd === 'plugin:android-keystore|set_item') {
      androidKeystoreBacking.set(args?.key ?? '', args?.value ?? '');
      return null;
    }
    if (cmd === 'plugin:android-keystore|remove_item') {
      androidKeystoreBacking.delete(args?.key ?? '');
      return null;
    }
    return null;
  });
  return { androidKeystoreBacking, mockInvoke };
});

vi.mock('@tauri-apps/api/core', () => ({
  invoke: mockInvoke,
}));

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
  saveCredentials,
  loadCredentials,
  clearCredentials,
  listServers,
  switchServer,
  removeServer,
  makeServerId,
  isHttpUrl,
  hasInsecureAck,
  setInsecureAck,
  KeychainError,
  androidKeystoreDriver,
  desktopSecureStorageDriver,
  resolveStorageDriver,
  setStorageDriverForTesting,
} from '../auth';
import * as authModule from '../auth';
import { setPlatformOverrideForTesting } from '../../navigation/platform';
import { secureStorage } from 'tauri-plugin-secure-storage-api';
import serverIdCases from '../../../../src-tauri/core/tests/fixtures/server_id.json';

beforeEach(() => {
  store.clear();
  androidKeystoreBacking.clear();
  setStorageDriverForTesting(null);
  setPlatformOverrideForTesting(null);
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

describe('token derivation lives in Rust (no client-side MD5)', () => {
  it('auth module exports no client-side token derivation', () => {
    // The old JS token generator (browser-side MD5 of password + salt) is
    // gone: the hash is computed by the derive_subsonic_token command in
    // Rust. The symbol name is concatenated so this test file never contains
    // the literal it asserts against.
    const removed = 'generate' + 'Token';
    expect(authModule).not.toHaveProperty(removed);
    expect(typeof authModule.generateSalt).toBe('function');
  });

  it('no module under src/ imports the browser MD5 library', () => {
    // Needles are built by concatenation so this test file does not contain
    // the literal it scans for — the ticket's evidence is a repo grep for the
    // library name coming back empty across src/.
    const forbidden = ['spark' + '-md5', 'Spark' + 'MD5'];
    const srcRoot = fileURLToPath(new URL('../../../', import.meta.url));
    const offenders: string[] = [];
    const walk = (dir: string): void => {
      for (const entry of readdirSync(dir)) {
        const path = join(dir, entry);
        if (statSync(path).isDirectory()) {
          walk(path);
          continue;
        }
        if (!/\.(ts|js|svelte)$/.test(entry)) continue;
        const source = readFileSync(path, 'utf8');
        if (forbidden.some((needle) => source.includes(needle))) offenders.push(path);
      }
    };
    walk(srcRoot);
    expect(offenders).toEqual([]);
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
      // Legacy entry predates the HTTP acknowledgement flag: HTTPS server,
      // so it must load as secure.
      allowInsecure: false,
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

describe('cleartext HTTP acknowledgement (allowInsecure)', () => {
  it('isHttpUrl classifies the scheme via the URL parser, not a string prefix', () => {
    expect(isHttpUrl('http://localhost:4533')).toBe(true);
    // A raw `startsWith('http://')` check misses both of these — they are
    // still cleartext and must not slip past the login acknowledgement gate.
    expect(isHttpUrl('HTTP://localhost:4533')).toBe(true);
    expect(isHttpUrl('  http://localhost:4533 ')).toBe(true);
    expect(isHttpUrl('https://music.example.com')).toBe(false);
    expect(isHttpUrl('HTTPS://music.example.com')).toBe(false);
    expect(isHttpUrl('not a url')).toBe(false);
    expect(isHttpUrl('')).toBe(false);
  });

  it('the acknowledgement survives a save → load cycle (app restart)', async () => {
    await saveCredentials('http://192.168.1.10:4533', 'admin', 'tok', 's', true);
    // loadCredentials re-reads everything from storage, exactly as on launch:
    expect((await loadCredentials())?.allowInsecure).toBe(true);
  });

  it('loads as false for an HTTPS server', async () => {
    await saveCredentials('https://music.example.com', 'admin', 'tok', 's', false);
    expect((await loadCredentials())?.allowInsecure).toBe(false);
  });

  it('clearCredentials clears the acknowledgement along with the credentials', async () => {
    await saveCredentials('http://192.168.1.10:4533', 'admin', 'tok', 's', true);
    expect(store.get('allowInsecure')).toBe('1');

    await clearCredentials();

    expect(store.has('allowInsecure')).toBe(false);
    expect(await loadCredentials()).toBeNull();
  });

  it('saving an HTTPS server after an HTTP one drops the stale acknowledgement', async () => {
    await saveCredentials('http://192.168.1.10:4533', 'admin', 'tok', 's', true);
    await saveCredentials('https://music.example.com', 'admin', 'tok2', 's2', false);

    expect(store.has('allowInsecure')).toBe(false);
    const creds = await loadCredentials();
    expect(creds?.serverUrl).toBe('https://music.example.com');
    expect(creds?.allowInsecure).toBe(false);
  });

  it('switchServer carries the acknowledgement per server and mirrors the flat key', async () => {
    await saveCredentials('https://music.example.com', 'secure', 'tok', 's', false);
    await saveCredentials('http://192.168.1.10:4533', 'lan', 'tok2', 's2', true);

    const lan = await switchServer(makeServerId('http://192.168.1.10:4533', 'lan'));
    expect(lan?.allowInsecure).toBe(true);
    expect(store.get('allowInsecure')).toBe('1');

    const secure = await switchServer(makeServerId('https://music.example.com', 'secure'));
    expect(secure?.allowInsecure).toBe(false);
    expect(store.has('allowInsecure')).toBe(false);
    expect((await loadCredentials())?.allowInsecure).toBe(false);
  });

  it('hasInsecureAck is false before anything was acknowledged', async () => {
    expect(await hasInsecureAck('http://192.168.1.10:4533', 'admin')).toBe(false);
    // Saved over HTTPS — never an acknowledgement to skip the warning with.
    await saveCredentials('https://music.example.com', 'admin', 'tok', 's');
    expect(await hasInsecureAck('https://music.example.com', 'admin')).toBe(false);
  });

  it('hasInsecureAck reads back what saveCredentials persisted (login round-trip)', async () => {
    await saveCredentials('http://192.168.1.10:4533', 'admin', 'tok', 's', true);

    // A fresh login attempt consults storage, not any in-memory flag:
    expect(await hasInsecureAck('http://192.168.1.10:4533', 'admin')).toBe(true);
    // …and only for that server id (url + user), not for a neighbour.
    expect(await hasInsecureAck('http://192.168.1.10:4533', 'other')).toBe(false);
    expect(await hasInsecureAck('http://10.0.0.5:4533', 'admin')).toBe(false);
  });

  it('hasInsecureAck fails closed when the keychain cannot be read', async () => {
    await saveCredentials('http://192.168.1.10:4533', 'admin', 'tok', 's', true);
    vi.mocked(secureStorage.getItem).mockImplementationOnce(async () => {
      throw new Error('keyring daemon unavailable');
    });

    // Fail closed → the login gate re-prompts instead of skipping the warning.
    expect(await hasInsecureAck('http://192.168.1.10:4533', 'admin')).toBe(false);
  });

  it('setInsecureAck(false) revokes the ack so the next login prompts again', async () => {
    await saveCredentials('http://192.168.1.10:4533', 'admin', 'tok', 's', true);
    const id = makeServerId('http://192.168.1.10:4533', 'admin');

    await setInsecureAck(id, false);

    expect(await hasInsecureAck('http://192.168.1.10:4533', 'admin')).toBe(false);
    expect((await loadCredentials())?.allowInsecure).toBe(false);
    // The flat mirror of the active server goes with it (no stale '1' left).
    expect(store.has('allowInsecure')).toBe(false);
    // Credentials themselves are untouched — revoking does not sign you out.
    expect((await loadCredentials())?.username).toBe('admin');
  });

  it('setInsecureAck(true) re-grants, and unknown ids are a no-op', async () => {
    await saveCredentials('http://192.168.1.10:4533', 'admin', 'tok', 's', false);
    const id = makeServerId('http://192.168.1.10:4533', 'admin');

    await setInsecureAck(id, true);
    expect(await hasInsecureAck('http://192.168.1.10:4533', 'admin')).toBe(true);
    expect(store.get('allowInsecure')).toBe('1');

    await setInsecureAck('no-such-server', false);
    expect(await hasInsecureAck('http://192.168.1.10:4533', 'admin')).toBe(true);
  });

  it('setInsecureAck aborts without writing when the list cannot be read', async () => {
    await saveCredentials('http://192.168.1.10:4533', 'admin', 'tok', 's', true);
    const id = makeServerId('http://192.168.1.10:4533', 'admin');
    const before = store.get('servers');
    vi.mocked(secureStorage.getItem).mockImplementationOnce(async () => {
      throw new Error('keyring daemon unavailable');
    });

    await expect(setInsecureAck(id, false)).rejects.toBeInstanceOf(KeychainError);
    // Read-before-write: the saved-server blob is byte-identical afterwards.
    expect(store.get('servers')).toBe(before);
    expect(await hasInsecureAck('http://192.168.1.10:4533', 'admin')).toBe(true);
  });
});

describe('keychain read/write failure safety', () => {
  /** Queue a single failing secure-storage read (keychain locked, daemon down). */
  function failNextRead(): void {
    vi.mocked(secureStorage.getItem).mockImplementationOnce(async () => {
      throw new Error('keyring daemon unavailable');
    });
  }

  /** Queue a single failing secure-storage write. */
  function failNextWrite(): void {
    vi.mocked(secureStorage.setItem).mockImplementationOnce(async () => {
      throw new Error('keyring write denied');
    });
  }

  function writeCount(): number {
    return vi.mocked(secureStorage.setItem).mock.calls.length;
  }

  function removeCount(): number {
    return vi.mocked(secureStorage.removeItem).mock.calls.length;
  }

  async function seedTwoServers(): Promise<string> {
    await saveCredentials('https://alpha.example', 'alice', 'fake-token-alpha', 'fake-salt-alpha');
    await saveCredentials('https://beta.example', 'bob', 'fake-token-beta', 'fake-salt-beta');
    return store.get('servers')!;
  }

  async function errorOf(p: Promise<unknown>): Promise<Error> {
    try {
      await p;
    } catch (e) {
      return e instanceof Error ? e : new Error(String(e));
    }
    throw new Error('expected the operation to reject');
  }

  it('absent entry → empty list and null credentials, with no error (first-run behaviour)', async () => {
    expect(await listServers()).toEqual([]);
    expect(await loadCredentials()).toBeNull();
    expect(await switchServer('anything')).toBeNull();
  });

  it('successful read with one server', async () => {
    await saveCredentials('https://one.example', 'alice', 'tok-1', 'salt-1');
    expect(await listServers()).toEqual([
      {
        id: makeServerId('https://one.example', 'alice'),
        serverUrl: 'https://one.example',
        username: 'alice',
      },
    ]);
    expect(await loadCredentials()).toMatchObject({ username: 'alice' });
  });

  it('successful read with multiple servers', async () => {
    await saveCredentials('https://a.example', 'alice', 'tok-a', 'salt-a');
    await saveCredentials('https://b.example', 'bob', 'tok-b', 'salt-b');
    const list = await listServers();
    expect(list.map((s) => s.username)).toEqual(['alice', 'bob']);
    expect(list.every((s) => !('token' in s))).toBe(true);
  });

  it('read failure → saveCredentials refuses to write; existing servers NOT overwritten', async () => {
    const before = await seedTwoServers();
    const writes = writeCount();
    failNextRead();

    await expect(
      saveCredentials('https://gamma.example', 'carol', 'fake-token-gamma', 'fake-salt-gamma'),
    ).rejects.toMatchObject({ name: 'KeychainError', failure: 'read' });

    expect(store.get('servers')).toBe(before);
    expect(writeCount()).toBe(writes); // nothing destructive was written
    expect(JSON.parse(store.get('servers')!)).toHaveLength(2);
  });

  it('read failure → removeServer refuses to clobber', async () => {
    const before = await seedTwoServers();
    const writes = writeCount();
    failNextRead();

    await expect(
      removeServer(makeServerId('https://alpha.example', 'alice')),
    ).rejects.toBeInstanceOf(KeychainError);

    expect(store.get('servers')).toBe(before);
    expect(writeCount()).toBe(writes);
    expect(JSON.parse(store.get('servers')!)).toHaveLength(2);
  });

  it('read failure → listServers/switchServer/loadCredentials reject instead of reporting empty', async () => {
    await seedTwoServers();
    failNextRead();
    await expect(listServers()).rejects.toMatchObject({ failure: 'read' });
    failNextRead();
    await expect(
      switchServer(makeServerId('https://alpha.example', 'alice')),
    ).rejects.toMatchObject({ failure: 'read' });
    failNextRead();
    await expect(loadCredentials()).rejects.toMatchObject({ failure: 'read' });
  });

  it('malformed stored JSON → distinguished from an empty list; destructive write refused', async () => {
    // A genuinely absent entry stays a legitimate empty result:
    expect(await listServers()).toEqual([]);

    store.set('servers', 'garbage-{not json');
    const writes = writeCount();
    await expect(listServers()).rejects.toMatchObject({
      name: 'KeychainError',
      failure: 'malformed',
    });
    await expect(loadCredentials()).rejects.toMatchObject({ failure: 'malformed' });
    await expect(
      saveCredentials('https://c.example', 'carol', 'fake-token-c', 'fake-salt-c'),
    ).rejects.toMatchObject({ failure: 'malformed' });

    expect(store.get('servers')).toBe('garbage-{not json'); // left untouched
    expect(writeCount()).toBe(writes);
  });

  it('wrong-shape stored value is malformed, not an empty list', async () => {
    store.set('servers', '{"id":"x"}'); // valid JSON but not an array
    await expect(listServers()).rejects.toMatchObject({ failure: 'malformed' });

    store.set('servers', '[1,2,3]'); // array with zero usable entries
    await expect(listServers()).rejects.toMatchObject({ failure: 'malformed' });
  });

  it('write failure → typed error; blob and active id unchanged (no partial state)', async () => {
    await saveCredentials('https://a.example', 'alice', 'fake-token-a', 'fake-salt-a');
    const serversBefore = store.get('servers');
    const activeBefore = store.get('active_server_id');
    failNextWrite();

    await expect(
      saveCredentials('https://b.example', 'bob', 'fake-token-b', 'fake-salt-b'),
    ).rejects.toMatchObject({ name: 'KeychainError', failure: 'write' });

    expect(store.get('servers')).toBe(serversBefore);
    expect(store.get('active_server_id')).toBe(activeBefore);
    expect(JSON.parse(store.get('servers')!)).toHaveLength(1);
  });

  it('write failure after the blob write leaves valid, complete data', async () => {
    await saveCredentials('https://a.example', 'alice', 'fake-token-a', 'fake-salt-a');
    const activeIdBefore = store.get('active_server_id');
    const setItemMock = vi.mocked(secureStorage.setItem);
    // 1st write (servers blob) succeeds, 2nd write (active id) fails:
    setItemMock.mockImplementationOnce(async (key, value) => {
      store.set(key, value);
    });
    setItemMock.mockImplementationOnce(async () => {
      throw new Error('keyring write denied');
    });

    await expect(
      saveCredentials('https://b.example', 'bob', 'fake-token-b', 'fake-salt-b'),
    ).rejects.toMatchObject({ name: 'KeychainError', failure: 'write' });

    // The blob is a complete, valid list (nothing lost, nothing corrupt):
    const blob = JSON.parse(store.get('servers')!);
    expect(blob).toHaveLength(2);
    expect(blob.map((s: { username: string }) => s.username)).toEqual(['alice', 'bob']);
    // Active pointer unchanged (still the old server):
    expect(store.get('active_server_id')).toBe(activeIdBefore);
  });

  it('migration read failure aborts before any write (legacy keys intact, no clobber)', async () => {
    store.set('serverUrl', 'https://legacy.example');
    store.set('username', 'bob');
    store.set('token', 'fake-token-legacy');
    store.set('salt', 'fake-salt-legacy');
    const writes = writeCount();
    const removes = removeCount();
    const getItemMock = vi.mocked(secureStorage.getItem);
    // 1st read (servers → absent) succeeds; 2nd read (legacy key) fails:
    getItemMock.mockImplementationOnce(async (key) => store.get(key) ?? null);
    getItemMock.mockImplementationOnce(async () => {
      throw new Error('keyring daemon unavailable');
    });

    await expect(
      saveCredentials('https://new.example', 'carol', 'fake-token-new', 'fake-salt-new'),
    ).rejects.toMatchObject({ name: 'KeychainError', failure: 'read' });

    expect(store.has('servers')).toBe(false);
    expect(store.get('serverUrl')).toBe('https://legacy.example');
    expect(writeCount()).toBe(writes);
    expect(removeCount()).toBe(removes);
  });

  it('clearCredentials aborts without changes when the active id cannot be read', async () => {
    const before = await seedTwoServers();
    const activeBefore = store.get('active_server_id');
    const removes = removeCount();
    failNextRead();

    await expect(clearCredentials()).rejects.toMatchObject({
      name: 'KeychainError',
      failure: 'read',
    });

    expect(store.get('servers')).toBe(before);
    expect(store.get('active_server_id')).toBe(activeBefore);
    expect(removeCount()).toBe(removes);
  });

  it('keychain error messages never leak credentials, tokens, salts, or URLs', async () => {
    const FAKE_TOKEN = 'fake-token-should-never-appear';
    const FAKE_SALT = 'fake-salt-should-never-appear';
    const FAKE_URL = 'https://zoe:fake-password@music.example.com';

    const messages: string[] = [];

    await saveCredentials(FAKE_URL, 'zoe', FAKE_TOKEN, FAKE_SALT);

    failNextRead();
    messages.push((await errorOf(saveCredentials(FAKE_URL, 'zoe', FAKE_TOKEN, FAKE_SALT))).message);

    // Malformed blob that literally contains credential material:
    store.set('servers', `${FAKE_TOKEN} ${FAKE_SALT} ${FAKE_URL}`);
    messages.push((await errorOf(listServers())).message);

    store.set('servers', JSON.stringify([]));
    failNextWrite();
    messages.push((await errorOf(saveCredentials(FAKE_URL, 'zoe', FAKE_TOKEN, FAKE_SALT))).message);

    expect(messages).toHaveLength(3);
    for (const msg of messages) {
      expect(msg.trim().length).toBeGreaterThan(0);
      expect(msg).not.toContain(FAKE_TOKEN);
      expect(msg).not.toContain(FAKE_SALT);
      expect(msg).not.toContain('fake-password');
      expect(msg).not.toContain(FAKE_URL);
      expect(msg).not.toMatch(/https?:\/\//);
      // Still actionable — names the subsystem the user must check:
      expect(msg).toMatch(/keychain|keyring/i);
    }
  });
});

// Shared with `src-tauri/src/subsonic_client.rs::server_id_matches_the_cross_language_fixture`.
// Rust `AuthConfig::server_id()` and this function are the same key; one
// fixture, asserted from both sides, so a change to either cannot drift alone.
describe('makeServerId cross-language parity', () => {
  it.each(serverIdCases)('$url + $user → $id', ({ url, user, id }) => {
    expect(makeServerId(url, user)).toBe(id);
  });
});

describe('Android Keystore StorageDriver dispatch (Rank 1A)', () => {
  it('routes desktop runtimes to tauri-plugin-secure-storage and Android runtimes to plugin:android-keystore', () => {
    setPlatformOverrideForTesting('desktop');
    expect(resolveStorageDriver()).toBe(desktopSecureStorageDriver);

    setPlatformOverrideForTesting('android');
    expect(resolveStorageDriver()).toBe(androidKeystoreDriver);
  });

  it('persists and reloads credentials across cold restart via Android Keystore without calling desktop secure-storage', async () => {
    setPlatformOverrideForTesting('android');

    await saveCredentials('https://navidrome.example', 'alex', 'tok-android', 'salt-android', false);
    expect(vi.mocked(secureStorage.setItem)).not.toHaveBeenCalled();
    expect(mockInvoke).toHaveBeenCalledWith('plugin:android-keystore|set_item', {
      key: 'servers',
      value: expect.any(String),
    });

    const loaded = await loadCredentials();
    expect(loaded).toEqual({
      serverUrl: 'https://navidrome.example',
      username: 'alex',
      token: 'tok-android',
      salt: 'salt-android',
      allowInsecure: false,
    });
    expect(vi.mocked(secureStorage.getItem)).not.toHaveBeenCalled();
  });

  it('fails closed with static KeychainError when Android Keystore read/write fails and never leaks credentials', async () => {
    setPlatformOverrideForTesting('android');
    await saveCredentials('https://navidrome.example', 'alex', 'secret-tok', 'secret-salt');
    const before = androidKeystoreBacking.get('servers');

    mockInvoke.mockRejectedValueOnce(new Error('KeyPermanentlyInvalidatedException: secret-tok'));
    let readErr: unknown;
    try {
      await saveCredentials('https://other.example', 'bob', 'tok2', 'salt2');
    } catch (e) {
      readErr = e;
    }
    expect(readErr).toBeInstanceOf(KeychainError);
    expect((readErr as KeychainError).failure).toBe('read');
    expect((readErr as KeychainError).message).not.toContain('secret-tok');
    expect((readErr as KeychainError).message).not.toContain('KeyPermanentlyInvalidatedException');
    expect(androidKeystoreBacking.get('servers')).toBe(before);

    mockInvoke.mockImplementation(async (cmd: string, args?: { key?: string; value?: string }) => {
      if (cmd === 'plugin:android-keystore|get_item') {
        return androidKeystoreBacking.get(args?.key ?? '') ?? null;
      }
      if (cmd === 'plugin:android-keystore|set_item') {
        throw new Error('AndroidKeyStore AEADBadTagException secret-salt');
      }
      return null;
    });

    let writeErr: unknown;
    try {
      await saveCredentials('https://other.example', 'bob', 'tok2', 'salt2');
    } catch (e) {
      writeErr = e;
    }
    expect(writeErr).toBeInstanceOf(KeychainError);
    expect((writeErr as KeychainError).failure).toBe('write');
    expect((writeErr as KeychainError).message).not.toContain('secret-salt');
  });
});
