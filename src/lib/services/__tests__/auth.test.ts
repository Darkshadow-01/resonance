import { describe, it, expect, vi, beforeEach } from 'vitest';
import SparkMD5 from 'spark-md5';

vi.mock('tauri-plugin-secure-storage-api', () => ({
  secureStorage: {
    setItem: vi.fn(),
    getItem: vi.fn(),
    removeItem: vi.fn(),
  },
}));

import { secureStorage } from 'tauri-plugin-secure-storage-api';
import {
  generateSalt,
  generateToken,
  saveCredentials,
  loadCredentials,
  clearCredentials,
} from '../auth';

beforeEach(() => {
  vi.clearAllMocks();
});

describe('generateSalt', () => {
  it('returns a 16-character string', () => {
    const salt = generateSalt();
    expect(salt).toHaveLength(16);
  });

  it('only contains alphanumeric characters', () => {
    const salt = generateSalt();
    expect(salt).toMatch(/^[a-zA-Z0-9]+$/);
  });

  it('generates different salts on successive calls', () => {
    const salts = new Set(Array.from({ length: 50 }, () => generateSalt()));
    expect(salts.size).toBeGreaterThan(1);
  });

  it('always produces valid output across many calls (exercises rejection sampling)', () => {
    for (let i = 0; i < 200; i++) {
      const salt = generateSalt();
      expect(salt).toHaveLength(16);
      expect(salt).toMatch(/^[a-zA-Z0-9]+$/);
    }
  });
});

describe('generateToken', () => {
  it('returns an MD5 hash of password + salt', () => {
    const token = generateToken('mysecret', 'abc123');
    const expected = SparkMD5.hash('mysecretabc123');
    expect(token).toBe(expected);
  });

  it('returns consistent results for same inputs', () => {
    const t1 = generateToken('pass', 'salt');
    const t2 = generateToken('pass', 'salt');
    expect(t1).toBe(t2);
  });

  it('returns different results for different passwords', () => {
    const t1 = generateToken('pass1', 'salt');
    const t2 = generateToken('pass2', 'salt');
    expect(t1).not.toBe(t2);
  });

  it('returns different results for different salts', () => {
    const t1 = generateToken('pass', 'salt1');
    const t2 = generateToken('pass', 'salt2');
    expect(t1).not.toBe(t2);
  });
});

describe('saveCredentials', () => {
  it('calls secureStorage.setItem for each credential (HTTPS path: no allowInsecure)', async () => {
    await saveCredentials('https://server.com', 'admin', 'tok123', 'salt456');

    expect(secureStorage.setItem).toHaveBeenCalledTimes(4);
    expect(secureStorage.setItem).toHaveBeenCalledWith('serverUrl', 'https://server.com');
    expect(secureStorage.setItem).toHaveBeenCalledWith('username', 'admin');
    expect(secureStorage.setItem).toHaveBeenCalledWith('token', 'tok123');
    expect(secureStorage.setItem).toHaveBeenCalledWith('salt', 'salt456');
    expect(secureStorage.removeItem).toHaveBeenCalledWith('allowInsecure');
  });

  it('persists allowInsecure when HTTP was confirmed', async () => {
    await saveCredentials('http://192.168.1.10:4533', 'admin', 'tok123', 'salt456', true);

    expect(secureStorage.setItem).toHaveBeenCalledWith('allowInsecure', '1');
  });
});

describe('loadCredentials', () => {
  it('returns credentials when all items exist', async () => {
    vi.mocked(secureStorage.getItem).mockImplementation(async (key: string) => {
      const store: Record<string, string> = {
        serverUrl: 'https://server.com',
        username: 'admin',
        token: 'tok123',
        salt: 'salt456',
      };
      return store[key] ?? null;
    });

    const creds = await loadCredentials();
    expect(creds).toEqual({
      serverUrl: 'https://server.com',
      username: 'admin',
      token: 'tok123',
      salt: 'salt456',
    });
  });

  it('returns null when any item is missing', async () => {
    vi.mocked(secureStorage.getItem).mockImplementation(async (key: string) => {
      if (key === 'token') return null;
      return 'value';
    });

    const creds = await loadCredentials();
    expect(creds).toBeNull();
  });

  it('returns null when no items exist', async () => {
    vi.mocked(secureStorage.getItem).mockResolvedValue(null);
    const creds = await loadCredentials();
    expect(creds).toBeNull();
  });
});

describe('clearCredentials', () => {
  it('calls secureStorage.removeItem for each key including allowInsecure', async () => {
    await clearCredentials();

    expect(secureStorage.removeItem).toHaveBeenCalledTimes(5);
    expect(secureStorage.removeItem).toHaveBeenCalledWith('serverUrl');
    expect(secureStorage.removeItem).toHaveBeenCalledWith('username');
    expect(secureStorage.removeItem).toHaveBeenCalledWith('token');
    expect(secureStorage.removeItem).toHaveBeenCalledWith('salt');
    expect(secureStorage.removeItem).toHaveBeenCalledWith('allowInsecure');
  });
});
