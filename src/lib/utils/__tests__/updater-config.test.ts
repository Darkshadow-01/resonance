import { describe, it, expect } from 'vitest';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

/**
 * The launch review's item 4 (release signing + update channel).
 *
 * The updater is wired: a maintainer-held minisign keypair signs the AppImage at
 * build time, and the matching public key is pinned in `tauri.conf.json`. The
 * pinned key is the trust anchor — without it, whoever controls the endpoint
 * controls code execution on user machines — so these tests hold the dangerous
 * half-states out, not just the happy path:
 *
 *   - no endpoint without a real, non-placeholder pinned pubkey,
 *   - no updater artifacts without that pubkey,
 *   - exactly one endpoint, and it is the project's own GitHub Releases
 *     `latest.json` (no third-party host, no telemetry),
 *   - the plugin is actually registered and permitted, so the UI cannot claim a
 *     capability the shell does not grant.
 *
 * Enablement sequence and the signing secrets: `RELEASE.md` §"Tauri updater".
 */
const ROOT = process.cwd();

type Updater = {
  pubkey?: unknown;
  endpoints?: unknown;
  [k: string]: unknown;
};

type Conf = {
  bundle?: { createUpdaterArtifacts?: unknown };
  plugins?: { updater?: Updater };
};

const conf = JSON.parse(readFileSync(join(ROOT, 'src-tauri/tauri.conf.json'), 'utf8')) as Conf;
const updater = conf.plugins?.updater;

/** A pubkey is only a trust anchor if it is a real, non-placeholder string. */
function isRealPubkey(value: unknown): boolean {
  if (typeof value !== 'string' || value.trim() === '') return false;
  return !/[<>]|TODO|FIXME|REPLACE|XXX|PUBLIC_KEY|PLACEHOLDER/i.test(value);
}

/** Tauri's `pubkey` is base64 of the minisign `.pub` file (two lines). */
function decodePubkey(value: string): string {
  return Buffer.from(value, 'base64').toString('utf8');
}

const EXPECTED_ENDPOINT =
  'https://github.com/Darkshadow-01/resonance/releases/latest/download/latest.json';

describe('updater config is fail-closed (item 4)', () => {
  it('never configures an endpoint without a real pinned pubkey', () => {
    if (!updater) return;
    if (updater.endpoints !== undefined) {
      // Endpoints without a trust anchor = anyone who controls the URL can
      // push code to every user. This must never exist.
      expect(Array.isArray(updater.endpoints)).toBe(true);
      expect(isRealPubkey(updater.pubkey)).toBe(true);
    }
    if (updater.pubkey !== undefined) {
      expect(isRealPubkey(updater.pubkey)).toBe(true);
    }
  });

  it('only emits updater artifacts when a pubkey is pinned', () => {
    if (conf.bundle?.createUpdaterArtifacts === true) {
      expect(isRealPubkey(updater?.pubkey)).toBe(true);
    }
  });

  it('is enabled: a real minisign anchor, one GitHub Releases endpoint', () => {
    expect(conf.bundle?.createUpdaterArtifacts).toBe(true);
    expect(updater).toBeDefined();

    const pubkey = updater!.pubkey as string;
    expect(isRealPubkey(pubkey)).toBe(true);

    // The decoded file carries the minisign header and the 56-char key line.
    const decoded = decodePubkey(pubkey);
    expect(decoded).toMatch(/^untrusted comment: minisign public key: [0-9A-F]{16}\n/);
    const keyLine = decoded.trim().split('\n')[1];
    expect(keyLine).toMatch(/^[A-Za-z0-9+/]{56}$/);

    // One host, and it is this project's own releases — the only network
    // destination besides the user's server.
    expect(updater!.endpoints).toEqual([EXPECTED_ENDPOINT]);
  });

  it('registers the plugin, grants the capability, and ships the JS bindings', () => {
    const cargo = readFileSync(join(ROOT, 'src-tauri/Cargo.toml'), 'utf8');
    expect(cargo).toMatch(/^tauri-plugin-updater\s*=/m);
    expect(cargo).toMatch(/^tauri-plugin-process\s*=/m);

    const lib = readFileSync(join(ROOT, 'src-tauri/src/lib.rs'), 'utf8');
    expect(lib).toContain('tauri_plugin_updater::Builder::new().build()');
    expect(lib).toContain('tauri_plugin_process::init()');

    const capability = JSON.parse(
      readFileSync(join(ROOT, 'src-tauri/capabilities/default.json'), 'utf8'),
    ) as { permissions: string[] };
    expect(capability.permissions).toContain('updater:default');
    expect(capability.permissions).toContain('process:allow-restart');

    const pkg = JSON.parse(readFileSync(join(ROOT, 'package.json'), 'utf8')) as {
      dependencies: Record<string, string>;
    };
    expect(pkg.dependencies['@tauri-apps/plugin-updater']).toBeTruthy();
    expect(pkg.dependencies['@tauri-apps/plugin-process']).toBeTruthy();
  });

  it('derives both manifests in the release workflow instead of hand-writing them', () => {
    const workflow = readFileSync(join(ROOT, '.github/workflows/release.yml'), 'utf8');
    // Built from the signed artifact, uploaded to a real release, and never
    // committed ahead of the build.
    expect(workflow).toContain('dist-artifacts/latest.json');
    expect(workflow).toContain('SHA256SUMS.txt');
    expect(workflow).toContain('TAURI_SIGNING_PRIVATE_KEY');
    expect(workflow).toContain('gh release create');
    expect(workflow).toContain('gh release upload');
  });

  it('keeps RELEASE.md honest: the updater is enabled and documents the secrets', () => {
    const release = readFileSync(join(ROOT, 'RELEASE.md'), 'utf8');
    expect(release).not.toMatch(/Tauri updater\s*\|\s*\*\*NOT READY/);
    expect(release).toContain('TAURI_SIGNING_PRIVATE_KEY');
    expect(release).toContain('latest.json');
  });
});
