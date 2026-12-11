import { describe, expect, it } from 'vitest';
import { createDemoQueue } from '../demoQueue';

/** The e2e shim injects the factory as source, so the source must stand alone. */
function assertStandaloneSource(source: string): void {
  expect(source).not.toMatch(/\bimport\b/);
  expect(source).not.toMatch(/\brequire\b/);
  expect(() => new Function(`return (${source});`)).not.toThrow();
}

describe('createDemoQueue serialisation', () => {
  it('toString() is standalone source with no import or require', () => {
    assertStandaloneSource(createDemoQueue.toString());
  });
});
