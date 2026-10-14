import { describe, it, expect } from 'vitest';
import { redactAuthInText, sanitizeErrorMessage } from '../redact';

/**
 * All credential-looking material in this file is a clearly fake placeholder.
 * Nothing here is a real token, salt, password, cookie, or header value.
 */
const FAKE = {
  token: 'FAKE_TOKEN_abc123XYZ',
  salt: 'FAKE_SALT_def456UVW',
  password: 'FAKE_PASSWORD_ghi789RST',
  user: 'FAKE_USER_01',
  cookie: 'FAKE_COOKIE_jkl012MNO',
  bearer: 'FAKE_BEARER_pqr345STU',
} as const;

const SENSITIVE = [FAKE.token, FAKE.salt, FAKE.password, FAKE.user, FAKE.cookie, FAKE.bearer];

/** Assert that no secret material survives anywhere in the output. */
function expectNoSecrets(out: string): void {
  for (const secret of SENSITIVE) {
    expect(out).not.toContain(secret);
  }
}

describe('redactAuthInText', () => {
  it('strips u/t/s from a query string', () => {
    const s =
      'failed for url: https://x.test/rest/stream?id=1&u=admin&t=deadbeef&s=salt123&v=1.16.1';
    const out = redactAuthInText(s);
    expect(out).not.toContain('deadbeef');
    expect(out).not.toContain('admin');
    expect(out).not.toContain('salt123');
    expect(out).toContain('id=1');
  });

  it('strips bare param form without leading ?', () => {
    const out = redactAuthInText('u=bob&t=abc&s=xyz leftover');
    expect(out).toBe('u=[redacted]&t=[redacted]&s=[redacted] leftover');
  });

  it('leaves plain text alone', () => {
    expect(redactAuthInText('Connection refused. Is the server running.')).toBe(
      'Connection refused. Is the server running.',
    );
  });

  describe('JSON token fields', () => {
    it('redacts quoted t/token/salt/password keys', () => {
      const input =
        `body={"t":"${FAKE.token}","token":"${FAKE.token}","salt":"${FAKE.salt}",` +
        `"password":"${FAKE.password}","u":"${FAKE.user}"}`;
      const out = redactAuthInText(input);
      expectNoSecrets(out);
      expect(out).toContain('"t":"[redacted]"');
      expect(out).toContain('"token":"[redacted]"');
      expect(out).toContain('"salt":"[redacted]"');
      expect(out).toContain('"password":"[redacted]"');
      expect(out).toContain('"u":"[redacted]"');
    });

    it('redacts single-quoted JSON-ish fields and spaced separators', () => {
      const out = redactAuthInText(`{'s': '${FAKE.salt}', 'password' : '${FAKE.password}'}`);
      expectNoSecrets(out);
      expect(out).toContain("'s': '[redacted]'");
    });

    it('redacts JSON with no whitespace and nested objects', () => {
      const out = redactAuthInText(`{"error":{"code":42,"message":"bad","t":"${FAKE.token}"}}`);
      expectNoSecrets(out);
      expect(out).toContain('"code":42');
    });
  });

  describe('query parameters', () => {
    it('redacts ?t=, &u= and &s= anywhere in a URL', () => {
      const out = redactAuthInText(
        `https://navidrome.test/rest/stream?u=${FAKE.user}&t=${FAKE.token}&s=${FAKE.salt}&id=7&f=json`,
      );
      expectNoSecrets(out);
      expect(out).toContain('id=7');
      expect(out).toContain('f=json');
    });

    it('redacts access_token style params via the _ delimiter', () => {
      const out = redactAuthInText(`retry with access_token=${FAKE.token} next`);
      expectNoSecrets(out);
      expect(out).toBe('retry with access_token=[redacted] next');
    });
  });

  describe('comma- and semicolon-delimited forms', () => {
    it('redacts ,t= and ;u= and ,s=', () => {
      const input = `failed params: ,t=${FAKE.token},u=${FAKE.user};s=${FAKE.salt} end`;
      const out = redactAuthInText(input);
      expectNoSecrets(out);
      expect(out).toContain('failed params:');
      expect(out).toContain(' end');
    });

    it('redacts comma-delimited word keys', () => {
      const out = redactAuthInText(`cfg: ,password=${FAKE.password};token=${FAKE.token}`);
      expectNoSecrets(out);
      expect(out).toBe('cfg: ,password=[redacted];token=[redacted]');
    });
  });

  describe('quoted forms', () => {
    it("redacts 'token':'…' and 't=…' quoted params", () => {
      const out = redactAuthInText(`sent 'token':'${FAKE.token}' and 't=${FAKE.token}'`);
      expectNoSecrets(out);
      expect(out).toContain("'token':'[redacted]'");
      expect(out).toContain("'t=[redacted]'");
    });

    it('redacts double-quoted values with spaces', () => {
      const out = redactAuthInText(`password: "${FAKE.password} trailing words" leaked`);
      expectNoSecrets(out);
      expect(out).toContain('password: "[redacted]"');
      expect(out).toContain(' leaked');
    });
  });

  describe('authenticated URLs', () => {
    it('redacts userinfo user:pass@host', () => {
      const out = redactAuthInText(
        `GET https://${FAKE.user}:${FAKE.password}@navidrome.test:4533/rest/ping failed`,
      );
      expectNoSecrets(out);
      expect(out).toContain('https://[redacted]@navidrome.test:4533/rest/ping failed');
    });

    it('redacts userinfo without a password', () => {
      const out = redactAuthInText(`https://${FAKE.user}@navidrome.test/rest/ping`);
      expectNoSecrets(out);
      expect(out).toBe('https://[redacted]@navidrome.test/rest/ping');
    });

    it('redacts auth query params inside an authenticated URL', () => {
      const out = redactAuthInText(
        `url https://host.test/rest/ping?u=${FAKE.user}&t=${FAKE.token}&s=${FAKE.salt}&v=1.16.1`,
      );
      expectNoSecrets(out);
      expect(out).toContain('v=1.16.1');
      expect(out).toContain('https://host.test/rest/ping');
    });

    it('leaves plain host:port URLs alone (no userinfo)', () => {
      expect(redactAuthInText('connect to http://192.168.1.10:4533 failed')).toBe(
        'connect to http://192.168.1.10:4533 failed',
      );
    });
  });

  describe('headers', () => {
    it('redacts Authorization and Cookie header values', () => {
      const input = `Authorization: Bearer ${FAKE.bearer}\nCookie: ${FAKE.cookie}\nother`;
      const out = redactAuthInText(input);
      expectNoSecrets(out);
      expect(out).toContain('Authorization:[redacted]');
      expect(out).toContain('Cookie:[redacted]');
      expect(out).toContain('\nother');
    });

    it('redacts authorization= query-style occurrences', () => {
      const out = redactAuthInText(`authorization=${FAKE.bearer} leaked`);
      expectNoSecrets(out);
      // Header-style values are redacted to end of line — the whole line goes.
      expect(out).toBe('authorization=[redacted]');
    });
  });

  describe('must NOT over-redact ordinary content', () => {
    it('keeps track ids intact', () => {
      const samples = [
        'failed to load track id=1042',
        'track_id=abc123 not found',
        'lookup for trackId=tr_9f2c returned nothing',
        'queued playlist pl-77 item 42',
        'id=42 offset=10 limit=60',
      ];
      for (const s of samples) {
        expect(redactAuthInText(s)).toBe(s);
      }
    });

    it('keeps music titles, artist names and plain prose intact', () => {
      const samples = [
        'Artist: The Beatles',
        'Album: Discovery',
        'Now playing: Mr. Brightside by The Killers',
        'Track not found: id=1042',
        'U: The Ballad of John and Yoko',
        'S.O.S. — ABBA',
        'Added “Time After Time” to playlist',
        'Nothing matched your search for “disco”',
      ];
      for (const s of samples) {
        expect(redactAuthInText(s)).toBe(s);
      }
    });

    it('keeps safe error categories intact', () => {
      const categories = [
        'Network unavailable',
        'Authentication failed.',
        'Server unavailable',
        'Request timed out',
        'Operation failed',
        'Connection failed',
        'HTTP 401',
        'ECONNREFUSED',
        'Sync failed',
      ];
      for (const c of categories) {
        expect(redactAuthInText(c)).toBe(c);
      }
    });
  });

  it('is idempotent', () => {
    const once = redactAuthInText(`t=${FAKE.token}&s=${FAKE.salt}`);
    expect(redactAuthInText(once)).toBe(once);
  });
});

describe('sanitizeErrorMessage', () => {
  it('uses Error.message and redacts', () => {
    const e = new Error('HTTP 401 for url https://a.b?t=secret');
    expect(sanitizeErrorMessage(e)).toBe('HTTP 401 for url https://a.b?t=[redacted]');
  });

  it('handles object with message', () => {
    expect(sanitizeErrorMessage({ message: 'oops t=abc' })).toBe('oops t=[redacted]');
  });

  it('handles non-error', () => {
    expect(sanitizeErrorMessage(42)).toBe('42');
  });

  it('uses the caller fallback when the throw carries no message', () => {
    expect(sanitizeErrorMessage(undefined, 'Could not create playlist')).toBe(
      'Could not create playlist',
    );
    expect(sanitizeErrorMessage(null, 'Wipe failed.')).toBe('Wipe failed.');
    expect(sanitizeErrorMessage({}, 'Could not switch server.')).toBe('Could not switch server.');
    expect(sanitizeErrorMessage('')).toBe('Unknown error');
  });

  it('never emits credential material from an Error', () => {
    const e = new Error(
      `GET https://${FAKE.user}:${FAKE.password}@host.test/rest/x?t=${FAKE.token}&s=${FAKE.salt}`,
    );
    const out = sanitizeErrorMessage(e);
    expectNoSecrets(out);
    expect(out).toContain('https://[redacted]@host.test/rest/x');
  });

  it('never emits credential material from a raw server response', () => {
    // Navidrome can return arbitrary strings in error bodies — attacker-influenced.
    const e = new Error(`{"error":"denied","password":"${FAKE.password}","salt":"${FAKE.salt}"}`);
    const out = sanitizeErrorMessage(e);
    expectNoSecrets(out);
    expect(out).toContain('"error":"denied"');
  });

  describe('preserves safe categories', () => {
    const categories = [
      'Network unavailable',
      'Authentication failed.',
      'Server unavailable',
      'Request timed out',
      'Operation failed',
      'Connection failed',
      'Failed to decode server response',
      'HTTP 503',
      'Search failed. Please try again.',
    ] as const;

    for (const category of categories) {
      it(`passes through "${category}" unchanged`, () => {
        expect(sanitizeErrorMessage(new Error(category))).toBe(category);
        expect(sanitizeErrorMessage(category)).toBe(category);
      });
    }
  });

  it('keeps the substrings the login flow branches on', () => {
    const auth = sanitizeErrorMessage(new Error('HTTP 401 Unauthorized'));
    expect(auth).toContain('401');
    const conn = sanitizeErrorMessage(new Error('ECONNREFUSED 192.168.1.5:4533'));
    expect(conn).toContain('ECONNREFUSED');
    expect(sanitizeErrorMessage(new Error('Connection failed'))).toContain('Connection failed');
  });
});
