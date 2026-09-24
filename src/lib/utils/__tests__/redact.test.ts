import { describe, it, expect } from 'vitest';
import { redactAuthInText, sanitizeErrorMessage } from '../redact';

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
});
