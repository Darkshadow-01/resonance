import { describe, it, expect } from 'vitest';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

/**
 * The launch review's item 4 (release signing + update channel), fail-closed half.
 *
 * The checksum + GPG signing landed in `55fada1`. The *updater* cannot be wired
 * end-to-end without a maintainer-held signing keypair: `createUpdaterArtifacts`
 * makes `tauri build` fail without `TAURI_SIGNING_PRIVATE_KEY`, and a committed
 * `pubkey` would be a trust anchor with no private key behind it — worse than no
 * updater at all, because whoever later controls the matching endpoint would own
 * code execution on user machines.
 *
 * So the config stays unset today, and this test makes the *enablement* safe
 * instead of the state: it enforces, mechanically, the rules whose violation is
 * the dangerous half-wired states. When the key does arrive, this is the gate
 * that stops the flip being done partially.
 *
 * Enable path and the exact remaining steps: `RELEASE.md` §"Tauri updater".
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

/** A pubkey is only a trust anchor if it is a real, non-placeholder string. */
function isRealPubkey(value: unknown): boolean {
  if (typeof value !== 'string' || value.trim() === '') return false;
  return !/[<>]|TODO|FIXME|REPLACE|XXX|PUBLIC_KEY|PLACEHOLDER/i.test(value);
}

function isNonEmptyStrings(value: unknown): boolean {
  return (
    Array.isArray(value) &&
    value.length > 0 &&
    value.every((e) => typeof e === 'string' && e.trim() !== '')
  );
}

describe('updater config is fail-closed (item 4)', () => {
  it('never configures an endpoint without a real pinned pubkey', () => {
    const updater = conf.plugins?.updater;
    if (!updater) return; // updater is not enabled — the safe, current state.
    if (updater.endpoints !== undefined) {
      // Endpoints without a trust anchor = anyone who controls the URL can
      // push code to every user. This must never exist.
      expect(isNonEmptyStrings(updater.endpoints)).toBe(true);
      expect(isRealPubkey(updater.pubkey)).toBe(true);
    }
    if (updater.pubkey !== undefined) {
      expect(isRealPubkey(updater.pubkey)).toBe(true);
    }
  });

  it('only emits updater artifacts when a pubkey is pinned', () => {
    if (conf.bundle?.createUpdaterArtifacts === true) {
      // Signing artefacts needs the private key; they are useless (and the
      // build fails) without one, and unverifiable without the pinned public
      // half.
      expect(isRealPubkey(conf.plugins?.updater?.pubkey)).toBe(true);
    }
  });

  it('keeps RELEASE.md honest about the updater while it is not enabled', () => {
    const release = readFileSync(join(ROOT, 'RELEASE.md'), 'utf8');
    const enabled = conf.plugins?.updater !== undefined;
    if (!enabled) {
      // The doc must not claim an updater exists when the config has none.
      expect(release).toMatch(/NOT YET ENABLED|not yet enabled/);
      expect(release).toMatch(/not enabled/i);
    }
  });
});
