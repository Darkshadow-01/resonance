// @vitest-environment jsdom
import { describe, it, expect, afterEach, vi } from 'vitest';
import {
  classifyPlaybackError,
  PLAYBACK_COPY,
  RETRYABLE,
  type PlaybackCause,
} from '../playback_errors';

/**
 * Ticket 19 — the classifier is the only thing standing between a backend
 * failure and the user, so its mapping is pinned here: every cause, the
 * fixed copy it renders, and what may be retried. The funnel around it
 * (retry-once / skip / reauth) is covered in player.test.ts.
 */

/** jsdom reports online; tests flip it per case and restore in afterEach. */
function setOnline(value: boolean): void {
  Object.defineProperty(window.navigator, 'onLine', {
    configurable: true,
    get: () => value,
  });
}

afterEach(() => {
  // Drop the instance-level getter so the prototype default (online) shows.
  delete (window.navigator as { onLine?: boolean }).onLine;
  vi.restoreAllMocks();
});

describe('PLAYBACK_COPY — fixed, per-cause, jargon-free', () => {
  it('pins the exact copy for every cause', () => {
    expect(PLAYBACK_COPY).toEqual({
      unreachable: 'Server unreachable — will retry when online',
      missing: 'Track unavailable on server',
      reauth: 'Sign-in expired — sign in again',
      permission: 'Not allowed on this server',
      unsupported: "This format isn't supported",
      transient: 'Network hiccup — skipped for now',
      unknown: 'Could not play this track',
    });
  });

  it('every cause is classified and retryability is total', () => {
    const causes: PlaybackCause[] = [
      'unreachable',
      'missing',
      'reauth',
      'permission',
      'unsupported',
      'transient',
      'unknown',
    ];
    expect(Object.keys(PLAYBACK_COPY).sort()).toEqual([...causes].sort());
    expect(Object.keys(RETRYABLE).sort()).toEqual([...causes].sort());
  });

  it('only plausibly-recoverable causes retry', () => {
    expect(RETRYABLE).toMatchObject({
      unreachable: true,
      transient: true,
      unknown: true,
      missing: false,
      reauth: false,
      permission: false,
      unsupported: false,
    });
  });
});

describe('classifyPlaybackError', () => {
  it('prefers the structured AppError type over any text', () => {
    expect(classifyPlaybackError({ type: 'Authentication', message: 'whatever' })).toBe('reauth');
    // Other structured types still fall through to the text rules.
    expect(classifyPlaybackError({ type: 'NotFound', message: 'HTTP 404' })).toBe('missing');
  });

  it('reads the native engine\u2019s structured types (slice 19f-d-2)', () => {
    // `Playback` is a format this build cannot decode or join — deterministic, so
    // never retried, whatever the message says.
    expect(classifyPlaybackError({ type: 'Playback', message: 'decode error: bad header' })).toBe(
      'unsupported',
    );
    // `Network` says *where* it failed, not whether another attempt could differ,
    // so it keeps falling through: unrecognised, one retry.
    expect(classifyPlaybackError({ type: 'Network', message: 'audio fetch failed' })).toBe(
      'unknown',
    );
    // …and when the message does carry a cause, the text rules still find it.
    expect(
      classifyPlaybackError({ type: 'Network', message: 'audio fetch failed: HTTP 404' }),
    ).toBe('missing');
  });

  it('maps media element codes (decode/source errors are deterministic)', () => {
    expect(classifyPlaybackError('Media error 3')).toBe('unsupported'); // DECODE
    expect(classifyPlaybackError('Media error 4')).toBe('unsupported'); // SRC_NOT_SUPPORTED
    expect(classifyPlaybackError('Media error 1')).toBe('transient'); // ABORTED
    expect(classifyPlaybackError('Media error')).toBe('transient'); // bare
    expect(classifyPlaybackError(new Error('Media error 2'))).toBe('transient'); // NETWORK online
  });

  it("treats the controller's probed outage string as unreachable (slice 14)", () => {
    // HtmlAudioController probes the stream URL on code 4 and reports
    // "Stream unreachable" when nothing answered — WebKitGTK maps server
    // outages onto the same code as a dead codec, and a format claim would
    // wrongly skip the track instead of holding the queue.
    expect(classifyPlaybackError('Stream unreachable')).toBe('unreachable');
    expect(classifyPlaybackError(new Error('Stream unreachable'))).toBe('unreachable');
  });

  it('treats a network media error as unreachable only while offline', () => {
    setOnline(false);
    expect(classifyPlaybackError('Media error 2')).toBe('unreachable');
    setOnline(true);
    expect(classifyPlaybackError('Media error 2')).toBe('transient');
  });

  it('any failure while offline is unreachable — before keyword rules run', () => {
    setOnline(false);
    expect(classifyPlaybackError('something entirely unrecognised')).toBe('unreachable');
    // …but deterministic media codes still win over the offline rule.
    expect(classifyPlaybackError('Media error 3')).toBe('unsupported');
  });

  it.each([
    ['Authentication error: session rejected', 'reauth'],
    ['Wrong username or password', 'reauth'],
    ['token authentication failed', 'reauth'],
    ['HTTP 401 unauthorized', 'reauth'],
    ['User is not authorized for this resource', 'permission'],
    ['HTTP 403 forbidden', 'permission'],
    ['This trial period has ended', 'permission'],
    ['the file was not found', 'missing'],
    ['track not found', 'missing'],
    ['HTTP 404 gone', 'missing'],
    ['request timed out after 30s', 'transient'],
    ['operation timeout', 'transient'],
    ['Connection failed: connection reset', 'unreachable'],
    ['could not connect to host', 'unreachable'],
    ['ECONNREFUSED 127.0.0.1:4533', 'unreachable'],
    ['unsupported codec: flac', 'unsupported'],
    ['Unsupported format: mp4', 'unsupported'],
  ])('classifies %s as %s', (text, cause) => {
    expect(classifyPlaybackError(text)).toBe(cause);
  });

  it('claims nothing about a bare network error (deliberately unknown)', () => {
    expect(classifyPlaybackError('Network error')).toBe('unknown');
    expect(classifyPlaybackError('Network error: something')).toBe('unknown');
  });

  it('defaults an unrecognised failure to unknown — no confident claims', () => {
    expect(classifyPlaybackError('???')).toBe('unknown');
    expect(classifyPlaybackError(new Error('kaboom'))).toBe('unknown');
    expect(classifyPlaybackError(undefined)).toBe('unknown');
    expect(classifyPlaybackError({})).toBe('unknown');
  });

  it('reads an Error by its message, through the redaction choke point', () => {
    expect(classifyPlaybackError(new Error('HTTP 401 invalid token'))).toBe('reauth');
    // Secrets in the message are irrelevant to the cause — and never exported.
    expect(classifyPlaybackError(new Error('HTTP 404 for t=abc123&u=alice'))).toBe('missing');
  });

  it('always returns a cause that has fixed copy (never raw text)', () => {
    const samples = ['Media error 4', 'HTTP 403', 'whatever the server said', 'kaboom', null];
    for (const raw of samples) {
      const cause = classifyPlaybackError(raw);
      expect(PLAYBACK_COPY[cause]).toBeTypeOf('string');
      expect(PLAYBACK_COPY[cause]).not.toContain(String(raw));
    }
  });
});
