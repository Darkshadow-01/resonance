import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { SubsonicError, buildSubsonicUrl, pingServer } from '../subsonic';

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
    vi.stubGlobal('fetch', vi.fn());
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it('returns true on successful ping', async () => {
    vi.mocked(fetch).mockResolvedValue({
      ok: true,
      json: async () => ({
        'subsonic-response': {
          status: 'ok',
          version: '1.16.1',
        },
      }),
    } as Response);

    const result = await pingServer(base, username, token, salt);
    expect(result).toBe(true);
  });

  it('throws SubsonicError on HTTP failure', async () => {
    vi.mocked(fetch).mockResolvedValue({
      ok: false,
      status: 401,
      statusText: 'Unauthorized',
    } as Response);

    await expect(pingServer(base, username, token, salt)).rejects.toThrow(SubsonicError);
  });

  it('throws SubsonicError when response status is "failed"', async () => {
    vi.mocked(fetch).mockResolvedValue({
      ok: true,
      json: async () => ({
        'subsonic-response': {
          status: 'failed',
          version: '1.16.1',
          error: { code: 40, message: 'Invalid credentials' },
        },
      }),
    } as Response);

    await expect(pingServer(base, username, token, salt)).rejects.toThrow('Invalid credentials');
  });

  it('throws SubsonicError on network error', async () => {
    vi.mocked(fetch).mockRejectedValue(new TypeError('Failed to fetch'));

    await expect(pingServer(base, username, token, salt)).rejects.toThrow(SubsonicError);
  });
});
