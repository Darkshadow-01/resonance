import { describe, expect, it } from 'vitest';
import { greet } from '../index';

describe('example package', () => {
  it('greets through its entry point', () => {
    expect(greet('Resonance')).toBe('Hello, Resonance!');
  });
});
