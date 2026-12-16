import { describe, it, expect } from 'vitest';
import { classifyHost, hostnameOf, httpLoginPolicy } from '../hostClass';

/**
 * The classification matrix the login gate depends on. Public over `http://`
 * must be refused by default while loopback/LAN keep working behind a
 * persisted per-server acknowledgement — so every bucket has a
 * representative here, plus the "https always allowed" escape hatch.
 */
describe('classifyHost', () => {
  it('loopback: localhost, 127.0.0.1, [::1]', () => {
    expect(classifyHost('localhost')).toBe('loopback');
    expect(classifyHost('http://localhost:8080')).toBe('loopback');
    expect(classifyHost('127.0.0.1')).toBe('loopback');
    expect(classifyHost('http://127.0.0.1:4533')).toBe('loopback');
    expect(classifyHost('[::1]')).toBe('loopback');
    expect(classifyHost('http://[::1]:4533')).toBe('loopback');
    expect(classifyHost('::1')).toBe('loopback');
  });

  it('private LAN: 10/8, 172.16/12, 192.168/16, 169.254/16, fd00::/8', () => {
    expect(classifyHost('10.0.0.5')).toBe('private');
    expect(classifyHost('http://10.0.0.5:4533')).toBe('private');
    expect(classifyHost('172.16.0.1')).toBe('private');
    expect(classifyHost('172.31.255.254')).toBe('private');
    expect(classifyHost('192.168.1.10')).toBe('private');
    expect(classifyHost('169.254.1.1')).toBe('private');
    expect(classifyHost('fd00::1')).toBe('private');
    expect(classifyHost('http://[fd00::1]:4533')).toBe('private');
  });

  it('public: 8.8.8.8 and hostnames like myserver.example.com', () => {
    expect(classifyHost('8.8.8.8')).toBe('public');
    expect(classifyHost('http://8.8.8.8')).toBe('public');
    expect(classifyHost('myserver.example.com')).toBe('public');
    expect(classifyHost('https://music.yourdomain.com')).toBe('public');
    expect(classifyHost('http://music.example.com:4533')).toBe('public');
    // Just outside each private block.
    expect(classifyHost('11.0.0.1')).toBe('public');
    expect(classifyHost('172.32.0.1')).toBe('public');
    expect(classifyHost('192.169.1.1')).toBe('public');
    expect(classifyHost('169.253.1.1')).toBe('public');
  });

  it('fail-closed: unparseable or empty input is public', () => {
    expect(classifyHost('')).toBe('public');
    expect(classifyHost('   ')).toBe('public');
    expect(classifyHost('not a host')).toBe('public');
  });

  it('is case/whitespace insensitive — a scheme trick cannot reclassify a host', () => {
    expect(classifyHost('HTTP://10.0.0.5')).toBe('private');
    expect(classifyHost('  HTTP://myserver.example.com  ')).toBe('public');
    expect(classifyHost('LocalHost')).toBe('loopback');
  });

  it('treats mDNS / private-DNS names as LAN hosts', () => {
    // Non-routable by construction: these resolve only on the local network,
    // so they take the acknowledgement path, not the public refusal.
    expect(classifyHost('http://nas.local')).toBe('private');
    expect(classifyHost('music.lan')).toBe('private');
    expect(classifyHost('box.internal')).toBe('private');
    expect(classifyHost('router.home.arpa')).toBe('private');
    // A name that merely *ends in* those letters is not a match.
    expect(classifyHost('notlocal')).toBe('public');
    expect(classifyHost('mylocal.example.com')).toBe('public');
  });
});

describe('hostnameOf', () => {
  it('accepts a URL, host:port, or bare host', () => {
    expect(hostnameOf('https://Music.Example.com/path?q=1')).toBe('music.example.com');
    expect(hostnameOf('music.example.com:4533')).toBe('music.example.com');
    expect(hostnameOf('user:pass@10.0.0.5:4533')).toBe('10.0.0.5');
    expect(hostnameOf('[::1]:4533')).toBe('::1');
    expect(hostnameOf('::1')).toBe('::1');
    expect(hostnameOf('')).toBe('');
  });
});

describe('httpLoginPolicy', () => {
  it('https is always allowed, whatever Require HTTPS says', () => {
    expect(httpLoginPolicy('https://music.example.com', true)).toBe('allow');
    expect(httpLoginPolicy('https://music.example.com', false)).toBe('allow');
    expect(httpLoginPolicy('https://nas.local:4533', true)).toBe('allow');
  });

  it('public http:// is blocked while Require HTTPS is on (the default)', () => {
    expect(httpLoginPolicy('http://myserver.example.com', true)).toBe('block');
    expect(httpLoginPolicy('http://8.8.8.8', true)).toBe('block');
  });

  it('public http:// falls back to an acknowledgement when Require HTTPS is off', () => {
    expect(httpLoginPolicy('http://myserver.example.com', false)).toBe('acknowledge');
  });

  it('loopback and LAN http:// always take the acknowledgement path', () => {
    for (const url of [
      'http://localhost:8080',
      'http://127.0.0.1:4533',
      'http://[::1]:4533',
      'http://10.0.0.5',
      'http://172.16.0.1',
      'http://192.168.1.10',
      'http://169.254.1.1',
      'http://[fd00::1]',
      'http://nas.local',
    ]) {
      expect(httpLoginPolicy(url, true), url).toBe('acknowledge');
      expect(httpLoginPolicy(url, false), url).toBe('acknowledge');
    }
  });

  it('fails closed for input it cannot parse', () => {
    expect(httpLoginPolicy('not-a-url', true)).toBe('block');
    expect(httpLoginPolicy('not-a-url', false)).toBe('block');
  });
});
