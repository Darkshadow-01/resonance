import { describe, it, expect } from 'vitest';
import { SubsonicResponseEnvelopeSchema } from '../domain';

describe('SubsonicResponseEnvelopeSchema', () => {
  it('parses a successful response', () => {
    const data = {
      'subsonic-response': {
        status: 'ok',
        version: '1.16.1',
        type: 'resonance',
        serverVersion: '0.50.0',
      },
    };
    const result = SubsonicResponseEnvelopeSchema.parse(data);
    expect(result['subsonic-response'].status).toBe('ok');
  });

  it('parses a failed response with error', () => {
    const data = {
      'subsonic-response': {
        status: 'failed',
        version: '1.16.1',
        error: {
          code: 40,
          message: 'Invalid credentials',
        },
      },
    };
    const result = SubsonicResponseEnvelopeSchema.parse(data);
    expect(result['subsonic-response'].status).toBe('failed');
    expect(result['subsonic-response'].error?.message).toBe('Invalid credentials');
  });

  it('rejects response with invalid status', () => {
    expect(() =>
      SubsonicResponseEnvelopeSchema.parse({
        'subsonic-response': { status: 'pending', version: '1.16.1' },
      }),
    ).toThrow();
  });
});
