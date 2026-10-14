import { describe, it, expect, vi, beforeEach } from 'vitest';
import { buildSubsonicUrl, pingServer, redactSubsonicUrl } from '../subsonic';
import vectors from '../../../../test-vectors/subsonic-url.json';

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
}));

import { invoke } from '@tauri-apps/api/core';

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

  it('throws Error on IPC failure', async () => {
    vi.mocked(invoke).mockRejectedValue(new Error('Connection failed'));

    await expect(pingServer(base, username, token, salt)).rejects.toThrow('Connection failed');
  });

  it('throws Error on auth failure', async () => {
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

  it('redacts a credential-bearing URL out of a backend error message', async () => {
    vi.mocked(invoke).mockRejectedValue(
      new Error(
        `request failed: ${base}/rest/ping?u=${username}&t=${token}&s=${salt}&v=1.16.1`,
      ),
    );

    const err = await pingServer(base, username, token, salt).catch((e: unknown) => e);
    expect(err).toBeInstanceOf(Error);
    const message = (err as Error).message;
    for (const secret of [username, token, salt]) {
      expect(message).not.toContain(secret);
    }
    expect(message).toContain('u=[redacted]');
    expect(message).toContain('t=[redacted]');
    expect(message).toContain('s=[redacted]');
  });
});

describe('buildSubsonicUrl error safety', () => {
  const username = 'admin';
  const token = 'abc123';
  const salt = 'xyz789';

  it('throws a message with no credentials and no input echo', () => {
    let caught: unknown;
    try {
      buildSubsonicUrl(
        'https://bad host/with?user=alice&pass=hunter2',
        'ping',
        username,
        token,
        salt,
      );
    } catch (e: unknown) {
      caught = e;
    }
    expect(caught).toBeInstanceOf(Error);
    const message = (caught as Error).message;
    expect(message).toBe('Invalid Subsonic server URL');
    // Nothing from the inputs — including serverUrl userinfo — may surface.
    for (const leak of [username, token, salt, 'alice', 'hunter2', 'bad host']) {
      expect(message).not.toContain(leak);
    }
  });

  it('never logs the built URL or its credentials', () => {
    const spies = (['log', 'info', 'warn', 'error', 'debug'] as const).map((method) =>
      vi.spyOn(console, method).mockImplementation(() => {}),
    );
    try {
      const url = buildSubsonicUrl(
        'https://navidrome.example.com',
        'stream',
        username,
        token,
        salt,
      );
      redactSubsonicUrl(url.toString());
      expect(spies.flatMap((s) => s.mock.calls)).toEqual([]);
    } finally {
      for (const spy of spies) spy.mockRestore();
    }
  });
});

describe('redactSubsonicUrl', () => {
  const base = 'https://navidrome.example.com';
  const username = 'admin';
  const token = 'abc123';
  const salt = 'xyz789';

  it('the minted stream URL contains u/t/s (the sinks need them)', () => {
    const url = buildSubsonicUrl(base, 'stream', username, token, salt).toString();
    expect(url).toContain('u=admin');
    expect(url).toContain('t=abc123');
    expect(url).toContain('s=xyz789');
  });

  it('removes every username/token/salt value from a built Subsonic URL', () => {
    const url = buildSubsonicUrl(base, 'stream', username, token, salt).toString();
    const redacted = redactSubsonicUrl(url);
    for (const secret of [username, token, salt]) {
      expect(redacted).not.toContain(secret);
    }
    expect(redacted).toContain('u=[redacted]');
    expect(redacted).toContain('t=[redacted]');
    expect(redacted).toContain('s=[redacted]');
    // Non-credential params and the endpoint stay readable for diagnostics.
    expect(redacted).toContain(`${base}/rest/stream`);
    expect(redacted).toContain('v=1.16.1');
    expect(redacted).toContain('c=resonance');
    expect(redacted).toContain('f=json');
  });

  it('is a no-op on a URL with no credentials', () => {
    const url = 'https://navidrome.example.com/rest/ping?v=1.16.1&c=resonance&f=json';
    expect(redactSubsonicUrl(url)).toBe(url);
  });

  it('redacts p/password/api_key/token params too', () => {
    const url =
      'https://host.example/x?p=enc:hunter2&password=hunter3&api_key=KEY123&token=TOK456&keep=1';
    const redacted = redactSubsonicUrl(url);
    for (const secret of ['hunter2', 'hunter3', 'KEY123', 'TOK456']) {
      expect(redacted).not.toContain(secret);
    }
    expect(redacted).toContain('keep=1');
  });

  it('strips URL userinfo and stays idempotent', () => {
    const url = `https://alice:s3cret@${base.split('//')[1]}/rest/x?u=${username}&t=${token}&s=${salt}`;
    const once = redactSubsonicUrl(url);
    expect(once).not.toContain('alice');
    expect(once).not.toContain('s3cret');
    expect(redactSubsonicUrl(once)).toBe(once);
  });

  it('redacts a credential-bearing URL embedded in an error string', () => {
    const message = `GET ${base}/rest/stream?u=${username}&t=${token}&s=${salt} returned 401`;
    const out = redactSubsonicUrl(message);
    for (const secret of [username, token, salt]) {
      expect(out).not.toContain(secret);
    }
    expect(out).toContain('returned 401');
  });

  it('leaves empty credential params alone (nothing to leak)', () => {
    const url = `${base}/rest/ping?t=&x=1`;
    expect(redactSubsonicUrl(url)).toBe(url);
  });
});

describe('buildSubsonicUrl contract vectors', () => {
  for (const v of vectors) {
    it(v.description, () => {
      const url = buildSubsonicUrl(v.serverUrl, v.endpoint, v.username, v.token, v.salt);

      const parsed = new URL(url);
      expect(parsed.pathname).toBe(v.expectedPath);

      for (const [key, expected] of Object.entries(v.expectedParams)) {
        expect(parsed.searchParams.get(key)).toBe(expected);
      }
    });
  }
});
