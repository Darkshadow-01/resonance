import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';

/**
 * Frontend ↔ Rust command contract.
 *
 * `invoke('…')` resolves by name at runtime, so a command the app calls but
 * Rust never registers into `generate_handler![]` fails only inside a packaged
 * build. Neither gate catches it: type-checking sees only the TS signature,
 * and the e2e shim mocks every command — it drifts with the frontend, not
 * with the backend. This test greps both sides of that seam directly.
 */

/** Every literal `invoke('name')` in src/, minus tests and Tauri plugin calls. */
function collectInvokes(dir: string, into: Set<string>): void {
  for (const entry of readdirSync(dir)) {
    const path = join(dir, entry);
    if (statSync(path).isDirectory()) {
      collectInvokes(path, into);
      continue;
    }
    if (entry.endsWith('.test.ts') || entry.endsWith('.spec.ts') || path.includes('__tests__')) {
      continue; // test mocks invent command names; they are not production calls.
    }
    if (!/\.(ts|svelte)$/.test(entry)) continue;
    const source = readFileSync(path, 'utf8');
    for (const match of source.matchAll(/invoke(?:<[^>]*>)?\(\s*['"]([^'"]+)['"]/g)) {
      const command = match[1]!;
      // `plugin:name|command` is served by a Tauri plugin, not this app.
      if (!command.includes(':') && !command.includes('|')) into.add(command);
    }
  }
}

describe('Tauri command contract', () => {
  it('registers every command the frontend invokes', () => {
    const invoked = new Set<string>();
    collectInvokes(join(process.cwd(), 'src'), invoked);
    // A silently-empty scan must not pass as "no drift".
    expect(invoked.size).toBeGreaterThan(30);

    const libRs = readFileSync(join(process.cwd(), 'src-tauri/src/lib.rs'), 'utf8');
    const block = /generate_handler!\[([\s\S]*?)\]/.exec(libRs)?.[1];
    expect(block, 'generate_handler! block in src-tauri/src/lib.rs').toBeTruthy();
    const registered = new Set(
      [...block!.matchAll(/^\s*([A-Za-z0-9_:]+)\s*,?\s*$/gm)].map((m) => m[1]!.split('::').pop()!),
    );

    const unregistered = [...invoked].filter((name) => !registered.has(name)).sort();
    expect(unregistered, 'invoked from src/ but never registered in lib.rs').toEqual([]);
  });

  /**
   * Discovery pins: the four optional-endpoint commands are the newest seam
   * and the ones most likely to be dropped from `generate_handler![]` during a
   * merge. Assert them by name so a regression names the missing command
   * instead of only failing the generic sweep above.
   */
  it('registers the four discovery commands the service exposes', () => {
    const service = readFileSync(
      join(process.cwd(), 'src/lib/services/discovery.ts'),
      'utf8',
    );
    const discoveryCommands = [
      'get_similar_songs_remote',
      'get_random_songs_remote',
      'get_top_songs_remote',
      'get_now_playing_remote',
    ];
    for (const command of discoveryCommands) {
      expect(service, `discovery.ts must invoke ${command}`).toContain(
        `invoke<${command === 'get_now_playing_remote' ? 'NowPlayingResult' : 'DiscoverySongs'}>('${command}'`,
      );
    }

    const libRs = readFileSync(join(process.cwd(), 'src-tauri/src/lib.rs'), 'utf8');
    const block = /generate_handler!\[([\s\S]*?)\]/.exec(libRs)?.[1];
    expect(block, 'generate_handler! block in src-tauri/src/lib.rs').toBeTruthy();
    for (const command of discoveryCommands) {
      expect(block, `lib.rs must register ${command}`).toContain(
        `commands::discovery::${command}`,
      );
    }
  });
});
