import { describe, expect, it } from 'vitest';
import { createDemoQueue } from '../demoQueue';
import { buildShimInitScript } from '../../../../tests/e2e/fixtures/shim';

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

  it('the full e2e init script has no import or require and parses as statements', () => {
    const src = buildShimInitScript({ authenticated: true });
    expect(src).not.toMatch(/\bimport\b/);
    expect(src).not.toMatch(/\brequire\b/);
    expect(() => new Function(src)).not.toThrow();
  });
});
