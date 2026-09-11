import { describe, it, expect, vi, beforeEach } from 'vitest';
import { SubsonicError, buildSubsonicUrl, pingServer } from '../subsonic';

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
}));

import { invoke } from '@tauri-apps/api/core';

describe('SubsonicError', () => {
  it('creates an error with message and code', () => {
    const err = new SubsonicError('Auth failed', 40);
    expect(err.message).toBe('Auth failed');
    expect(err.code).toBe(40);
    expect(err.name).toBe('SubsonicError');
    expect(err instanceof Error).toBe(true);
  });

  it('creates an error with message only', () => {
    const err = new SubsonicError('Something broke');
    expect(err.message).toBe('Something broke');
    expect(err.code).toBeUndefined();
  });
});

describe('buildSubsonicUrl', () => {
  const base = 'https://navidrome.example.com';
  const username = 'admin';
  const token = 'abc123';
  const salt = 'xyz789';

  it('builds a URL with /rest/ prefix added automatically', () => {
    const url = buildSubsonicUrl(base, 'ping', username, token, salt);
    expect(url.pathname).toBe('/rest/ping');
  });

  it('builds a URL when endpoint already has /rest/ prefix', () => {
    const url = buildSubsonicUrl(base, '/rest/ping', username, token, salt);
    expect(url.pathname).toBe('/rest/ping');
  });

  it('trims trailing slash from serverUrl', () => {
    const url = buildSubsonicUrl(base + '/', 'ping', username, token, salt);
    expect(url.origin).toBe('https://navidrome.example.com');
  });

  it('includes all auth query params', () => {
    const url = buildSubsonicUrl(base, 'ping', username, token, salt);
    expect(url.searchParams.get('u')).toBe(username);
    expect(url.searchParams.get('t')).toBe(token);
    expect(url.searchParams.get('s')).toBe(salt);
    expect(url.searchParams.get('v')).toBe('1.16.1');
    expect(url.searchParams.get('c')).toBe('resonance');
    expect(url.searchParams.get('f')).toBe('json');
  });

  it('handles complex endpoint paths', () => {
    const url = buildSubsonicUrl(base, 'getAlbumList2', username, token, salt);
    expect(url.pathname).toBe('/rest/getAlbumList2');
  });
});

describe('pingServer', () => {
  const base = 'https://navidrome.example.com';
  const username = 'admin';
  const token = 'abc123';
  const salt = 'xyz789';

  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('returns true on successful ping', async () => {
    vi.mocked(invoke).mockResolvedValue(undefined);

    const result = await pingServer(base, username, token, salt);
    expect(result).toBe(true);
    expect(invoke).toHaveBeenCalledWith('ping_server', {
      serverUrl: base,
      username,
      token,
      salt,
    });
  });

  it('throws SubsonicError on IPC failure', async () => {
    vi.mocked(invoke).mockRejectedValue(new Error('Connection failed'));

    await expect(pingServer(base, username, token, salt)).rejects.toThrow(SubsonicError);
    await expect(pingServer(base, username, token, salt)).rejects.toThrow('Connection failed');
  });

  it('throws SubsonicError on auth failure', async () => {
    vi.mocked(invoke).mockRejectedValue(new Error('Invalid credentials'));

    await expect(pingServer(base, username, token, salt)).rejects.toThrow('Invalid credentials');
  });

  it('passes credentials to Rust command, not to URL', async () => {
    vi.mocked(invoke).mockResolvedValue(undefined);

    await pingServer(base, username, token, salt);
    expect(invoke).toHaveBeenCalledWith('ping_server', {
      serverUrl: base,
      username,
      token,
      salt,
    });
  });
});
