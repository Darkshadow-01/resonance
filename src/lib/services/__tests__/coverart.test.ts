import { describe, it, expect, vi } from 'vitest';

vi.mock('$lib/services/subsonic', () => ({
  buildSubsonicUrl: (
    serverUrl: string,
    endpoint: string,
    username: string,
    token: string,
    salt: string,
  ) => {
    const url = new URL(`${serverUrl}/rest/${endpoint}`);
    url.searchParams.set('u', username);
    url.searchParams.set('t', token);
    url.searchParams.set('s', salt);
    url.searchParams.set('v', '1.16.1');
    url.searchParams.set('c', 'resonance');
    url.searchParams.set('f', 'json');
    return url;
  },
}));

import { getCoverArtUrl } from '../coverart';

const testAuth = {
  serverUrl: 'https://music.example.com',
  username: 'admin',
  token: 'abc123',
  salt: 'xyz789',
};

describe('getCoverArtUrl', () => {
  it('returns null when coverArt is null', () => {
    expect(getCoverArtUrl(testAuth, null)).toBeNull();
  });

  it('returns a valid URL with cover art ID and default size', () => {
    const url = getCoverArtUrl(testAuth, 'al-123abc');
    expect(url).toContain('getCoverArt');
    expect(url).toContain('id=al-123abc');
    expect(url).toContain('size=300');
  });

  it('uses custom size parameter', () => {
    const url = getCoverArtUrl(testAuth, 'al-123abc', '500');
    expect(url).toContain('size=500');
  });

  it('includes auth parameters', () => {
    const url = getCoverArtUrl(testAuth, 'al-123abc');
    expect(url).toContain('u=admin');
    expect(url).toContain('t=abc123');
    expect(url).toContain('s=xyz789');
  });

  it('returns null when auth fields are missing', () => {
    expect(
      getCoverArtUrl({ serverUrl: null, username: null, token: null, salt: null }, 'al-1'),
    ).toBeNull();
  });
});
