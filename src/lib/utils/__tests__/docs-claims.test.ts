import { describe, it, expect } from 'vitest';
import { readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';

/**
 * Doc-claim guards for the documentation reconciliation (ticket 41) and the
 * evidence/claim sweep (ticket 45).
 *
 * Every string below was a claim documentation made about the shipped app that
 * was FALSE or STALE at reconciliation time. The docs were corrected; this
 * test makes the correction durable — the specific lie must never come back,
 * however the surrounding prose evolves. Companion to `privacy-docs.test.ts`
 * (tickets 06/41): that file guards policy claims, this one guards the rest.
 *
 * A failure here means a document started promising behavior the code does not
 * implement again. Fix the document, not the test.
 */
const ROOT = process.cwd();

function read(path: string): string {
  return readFileSync(join(ROOT, path), 'utf8');
}

/** file → phrases that must not appear anywhere in it. */
const FORBIDDEN: Record<string, string[]> = {
  'SECURITY.md': [
    // rate limiter persists to rate_limit_state with backoff (ticket 09)
    'resets when the application restarts',
    'Rate limiter resets on application restart',
    // artist images are proxied through cover://localhost/remote (ticket 01)
    'follow-up is pending',
    // stream:// is the shipped playback path, not "designed to go through"
    'Media streams go through the webview',
    // ticket 45 — no signing credentials exist; RELEASE.md marks it DEFERRED
    'code signing is enabled',
    'releases are code-signed',
    // ticket 45 — the library database is plaintext on disk by design
    'library database is encrypted',
  ],
  'PRIVACY.md': [
    '(resets on app restart)',
    // CSP: media/images load via stream:// + cover:// only, never http(s)
    'media and image loads are permitted over http/https',
    // Settings exposes cap + retention TTL (ticket 15)
    'no control to change it yet',
    // ticket 45 — no encryption layer over the local SQLite file
    'encrypted at rest',
    'The library database is encrypted',
  ],
  'README.md': [
    // repo lints with `npm run lint`; rtk is not the documented entry point
    'rtk lint',
    // ticket 45 — the Tauri updater is NOT READY / NOT ENABLED (RELEASE.md)
    'Auto-update is supported',
    'Release artifacts are **signed**',
    // ticket 45 — mobile.yml is advisory; no device has ever run the build
    'verified on a physical device',
    // ADR-0009 — Android is a development target; the engine *has* been
    // measured on a phone (tickets 59/60), but nothing about Android may be
    // claimed as supported, and the old blanket "no physical-device
    // verification" is gone because it is no longer true
    'no physical-device verification',
    'Android is supported',
    // brand-guidelines §5 "Resolved Contradictions" — the README may describe
    // Opus honestly (the server transcodes it), but must not advertise it as a
    // natively supported format, and must not claim parity with a commercial
    // product.
    'Opus support',
    'supports Opus',
    'Apple Music-level',
  ],
  'src/lib/views/Landing.svelte': [
    // brand-guidelines §5 rule 2 — the canon is not a claim. The canon products
    // are cited in ADR-0007/0008 and docs/design-references/ and must not be
    // named on the marketing surface, where naming them reads as parity.
    // Rule 1, no unclaimed codec, is enforced structurally instead: the format
    // list is rendered from formats.ts, formats.test.ts pins the exclusion, and
    // (capability invariant) it now reads the engine's own `DECODED_FORMATS` out
    // of src-tauri/src/audio/decode.rs so the two cannot drift.
    'Apple Music',
    'Spotify',
  ],
  'RELEASE.md': [
    // The updater is enabled; what remains deferred is code signing, so no row
    // may claim the binaries themselves are signed.
    'releases are code-signed',
    'binaries are code-signed',
  ],
  'DESIGN.md': [
    // fonts are self-hosted via src/fonts.css + static/fonts (ticket 41)
    'googleapis',
    'pulls the three families from Google Fonts',
  ],
  'docs/brand-guidelines.md': ['googleapis', 'Google Fonts `@import`'],
  'CONTEXT.md': [
    // queue_state persists the queue in SQLite (never to the server)
    'not saved to the database or the server',
    // audio_engine.rs / rodio were removed; AudioController is the path
    'rodio::Player',
    // subsonic_client now exposes narrow capability traits
    'One adapter — not behind a trait',
  ],
  'CHANGELOG.md': [
    // shipped: MPRIS (ticket 21), diagnostics export (40), getSong route (38),
    // +error.svelte + global handlers (23)
    'MPRIS / OS media keys not wired',
    'Log export UI not implemented',
    'No unified frontend',
    'not wired; no standalone track route',
  ],
  'docs/TRD.md': [
    'crate exists in Cargo.toml', // rodio was removed from Cargo.toml
    'IN PROGRESS (Phase 3)', // offline caching shipped
    'crate writing to local rotating log files', // tracing → stdout fmt
    '43 IPC command', // 73 #[tauri::command] today
    '5 tables, 3 FTS5', // 36 CREATE TABLE + 6 FTS5 virtual tables
    // MD5 derivation is Rust-side now (needle concatenated: the repo forbids
    // this literal under src/ — see auth.test.ts)
    'spark' + '-md5`, ~5KB',
    'audio_engine.rs', // file deleted
    // ADR-0009 — the engine has been measured on a device since this line was written
    'No physical-device verification has been performed',
  ],
  'docs/memory.md': [
    '`spark' + '-md5` to generate',
    'exists in Rust but is not the active path',
    'No system media controls yet',
    // ADR-0009 — corrected to what the device passes actually measured
    'remain unverified on physical devices',
  ],
  'docs/implementation-plan.md': ['current: 482 TS + 167 Rust'],
  'docs/PRD.md': [
    '482 TypeScript + 167 Rust',
    // brand-guidelines §5 rule 2 — the exact retracted parity phrasings must not
    // come back. Naming the canon inside an internal doc is allowed (and the new
    // wording does); *promising its experience* in the goal is not.
    'brings flagship commercial app quality',
    'the premium, fluid experience of top-tier commercial streaming apps',
  ],
  'docs/operations/CI_AND_RELEASE.md': [
    'exactly two workflow files', // ci.yml + mobile.yml + release.yml
  ],
  'docs/app-flow.html': [
    'Bypass SSL verification', // no SSL bypass; Require HTTPS + typed confirm
    'Splash Screen:', // no splash screen
    'Top Result (Hero card)', // sectioned Artists/Albums/Tracks results
    'fuzzy filtering', // FTS5 prefix AND, not fuzzy
    'Drag-and-drop to reorder', // Move up / Move down buttons
    'Toggle gapless playback', // gapless not implemented
    'glassmorphism blur', // design lint bans it; nav is token surfaces
    'Instantly filters the local DB', // no global "Show Downloaded Only"
    'Re-sync metadata button', // the button is "Full Resync"
    'Opt-in/out of crash reporting', // no crash reporter exists at all
  ],
  'docs/design-references/sites.md': [
    // The set grew to six with one deliberate exception to the protocol rule.
    // The old count would mean the exception row and its stated rule were
    // dropped while the table kept looking complete.
    'Five references, chosen because',
    // BitChord is GPL-3.0 and this repo is MIT — the one-way door is the point
    // of the entry, so an edit that quietly re-licenses it must fail.
    'MIT-licensed reference',
  ],
};

/** file → phrases that must appear (positive proof of the fix). */
const REQUIRED: Record<string, string[]> = {
  'SECURITY.md': [
    'survives application restarts',
    'rate_limit_state',
    // The updater is enabled; the honest limit is now that the *binaries* are
    // not code-signed, which must stay stated.
    'not code-signed',
  ],
  'README.md': [
    'npm run lint',
    'Release binaries are **not code-signed**',
    // ADR-0009 — the Android bullet states the decision and links its source,
    // instead of the blanket "no physical-device verification" it carried while
    // nobody had run the build (true then, false once tickets 59/60 measured it)
    'not a supported platform',
    'docs/adr/0009-android-support-status.md',
  ],
  'CHANGELOG.md': ['Credential-free playback protocol', 'ci-success'],
  'CONTEXT.md': ['stream://localhost'],
  'RELEASE.md': [
    '**Status: enabled.**',
    'TAURI_SIGNING_PRIVATE_KEY',
    'latest.json',
    // Slice 20 — the checkable integrity path is documented and points at a
    // real script, so it cannot be described as done while the file is absent.
    'SHA256SUMS.txt.asc',
    'scripts/verify-release.sh',
    // and it must keep stating the limit: the binaries themselves are not signed.
    'Does not prove',
  ],
  'PRIVACY.md': [
    // ticket 45 — plaintext-on-disk disclosure is the truth about the DB
    'plaintext on disk',
  ],
  'docs/RC_AUDIT.md': ['Accuracy note (2026-10-05'],
  'docs/TRD.md': ['Accuracy note (2026-10-05'],
  'docs/PRD.md': ['Accuracy note (2026-10-05'],
  'docs/operations/CI_AND_RELEASE.md': ['Accuracy note (2026-10-05'],
  'docs/app-flow.html': ['Accuracy note (2026-10-05'],
  'docs/memory.md': ['derive_subsonic_token'],
  // ticket 45 — the signed verified/unverified matrix exists
  'docs/evidence-matrix.md': ['Not verified in this environment', 'ADR-0009'],
  // ADR-0009 — the decision document exists and still says what it decided, and
  // the public claim is bound to it at the site a user actually reads
  'docs/adr/0009-android-support-status.md': ['development target'],
  'src/lib/views/Landing.svelte': ['Android in the works'],
  // brand-guidelines §5 "Resolved Contradictions" must keep the decision, and
  // keep naming the artifacts that enforce it — otherwise the resolutions
  // become prose that drifted from the mechanisms again.
  'docs/brand-guidelines.md': [
    'Resolved Contradictions',
    'formats.ts',
    'docs/eval.md',
    'SHA256SUMS.txt',
  ],
  // The reference set gained a copyleft member. This project may take measured
  // values from it and nothing else, and that constraint has to travel with the
  // notes — a deleted sentence is how a GPL reference becomes a copied asset.
  'docs/design-references/sites.md': ['BitChord', 'GPL-3.0', 'never code or assets'],
  'docs/design-references/extracted/bit-chord.md': ['GPL-3.0', 'backdrop-filter', 'refraction'],
  'replica/bit-chord.md': ['GPL-3.0', 'Clean-room'],
};

describe('docs do not repeat claims reconciled in tickets 41 and 45', () => {
  it.each(Object.entries(FORBIDDEN))(
    '%s contains none of the retracted claims',
    (file, phrases) => {
      const body = read(file);
      const offenders = phrases.filter((p) => body.includes(p));
      expect(offenders, `stale claim(s) present in ${file}`).toEqual([]);
    },
  );

  it.each(Object.entries(REQUIRED))('%s carries the corrected claim', (file, phrases) => {
    const body = read(file);
    const missing = phrases.filter((p) => !body.includes(p));
    expect(missing, `corrected claim missing from ${file}`).toEqual([]);
  });

  // Slice 20 — the release-integrity doc names a verification script; that
  // script must exist and be runnable, or the promise is unverified prose.
  it('scripts/verify-release.sh exists and is executable', () => {
    const path = join(ROOT, 'scripts/verify-release.sh');
    const mode = statSync(path).mode;
    expect(mode & 0o111, 'verify-release.sh must be executable').not.toBe(0);
    expect(readFileSync(path, 'utf8')).toContain('sha256sum -c');
  });
});
