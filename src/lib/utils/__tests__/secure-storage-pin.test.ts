import { describe, it, expect } from 'vitest';
import { readFileSync, existsSync } from 'node:fs';
import { join } from 'node:path';

/**
 * The launch review's item 5, made durable: the one dependency that holds every
 * user's credentials must stay pinned exactly and audited, and the supply-chain
 * policy that surrounds it must not be loosened quietly.
 *
 * See `docs/adr/0010-secure-storage-dependency.md`. A failure here means either
 * the pin drifted back to a caret or the audit it points at was removed — fix the
 * cause, not the test.
 */
const ROOT = process.cwd();

function read(path: string): string {
  return readFileSync(join(ROOT, path), 'utf8');
}

describe('credential-plugin pin (ADR-0010)', () => {
  const cargo = read('src-tauri/Cargo.toml');

  it('pins tauri-plugin-secure-storage exactly, not with a caret', () => {
    expect(cargo).toMatch(/^tauri-plugin-secure-storage\s*=\s*"=1\.5\.0"$/m);
    // The unpinned form must not come back.
    expect(cargo).not.toMatch(/^tauri-plugin-secure-storage\s*=\s*"1\.5\.0"/m);
    expect(cargo).not.toMatch(/^tauri-plugin-secure-storage\s*=\s*"[~^]?1\.5\.0"/m);
  });

  it('keeps the audit the pin points at', () => {
    const adr = 'docs/adr/0010-secure-storage-dependency.md';
    expect(existsSync(join(ROOT, adr)), `${adr} should exist`).toBe(true);
    const text = read(adr);
    // It must actually record the pin and the audited version.
    expect(text).toContain('=1.5.0');
    expect(text).toMatch(/keyring/i);
    // And it must be discoverable from SECURITY.md.
    expect(read('SECURITY.md')).toContain('0010-secure-storage-dependency.md');
  });

  it('does not loosen the registry policy the audit relies on', () => {
    const deny = read('deny.toml');
    expect(deny).toMatch(/^unknown-registry\s*=\s*"deny"/m);
    expect(deny).toMatch(/^unknown-git\s*=\s*"deny"/m);
  });
});
