import { afterEach, describe, expect, it, vi } from 'vitest';
import { read, write } from '../storage';

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('storage adapter', () => {
  it('decodes a stored value and falls back when absent', () => {
    const data: Record<string, string> = { 'resonance.x': '21' };
    vi.stubGlobal('localStorage', {
      getItem: (key: string) => data[key] ?? null,
      setItem: (key: string, value: string) => {
        data[key] = value;
      },
      removeItem: (key: string) => {
        delete data[key];
      },
    });

    expect(read('resonance.x', Number, 0)).toBe(21);
    expect(read('resonance.missing', Number, 0)).toBe(0);
  });

  it('returns the fallback when decoding throws', () => {
    vi.stubGlobal('localStorage', {
      getItem: () => '{broken json',
    });
    expect(read('resonance.x', (raw) => JSON.parse(raw) as unknown, null)).toBeNull();
  });

  it('writes, removes on null and swallows quota failures', () => {
    const data: Record<string, string> = {};
    vi.stubGlobal('localStorage', {
      getItem: (key: string) => data[key] ?? null,
      setItem: (key: string, value: string) => {
        data[key] = value;
      },
      removeItem: (key: string) => {
        delete data[key];
      },
    });

    expect(write('resonance.x', 'true')).toBe(true);
    expect(data['resonance.x']).toBe('true');
    expect(write('resonance.x', null)).toBe(true);
    expect(data['resonance.x']).toBeUndefined();

    vi.stubGlobal('localStorage', {
      getItem: () => null,
      setItem: () => {
        throw new Error('quota exceeded');
      },
      removeItem: () => {},
    });
    expect(write('resonance.x', 'value')).toBe(false);
  });

  it('is a no-op and falls back when localStorage is unavailable', () => {
    vi.stubGlobal('localStorage', undefined);
    expect(read('resonance.x', Number, 7)).toBe(7);
    expect(write('resonance.x', '1')).toBe(false);
  });
});
