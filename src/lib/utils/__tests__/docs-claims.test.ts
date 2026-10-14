import { describe, it, expect } from 'vitest';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

/**
 * Doc-claim guards for the documentation reconciliation (ticket 41).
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
  ],
  'PRIVACY.md': [
    '(resets on app restart)',
    // CSP: media/images load via stream:// + cover:// only, never http(s)
    'media and image loads are permitted over http/https',
    // Settings exposes cap + retention TTL (ticket 15)
    'no control to change it yet',
  ],
  'README.md': [
    // repo lints with `npm run lint`; rtk is not the documented entry point
    'rtk lint',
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
  ],
  'docs/memory.md': [
    '`spark' + '-md5` to generate',
    'exists in Rust but is not the active path',
    'No system media controls yet',
  ],
  'docs/implementation-plan.md': ['current: 482 TS + 167 Rust'],
  'docs/PRD.md': ['482 TypeScript + 167 Rust'],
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
  ],
};

/** file → phrases that must appear (positive proof of the fix). */
const REQUIRED: Record<string, string[]> = {
  'SECURITY.md': ['survives application restarts', 'rate_limit_state'],
  'README.md': ['npm run lint'],
  'CHANGELOG.md': ['Credential-free playback protocol', 'ci-success'],
  'CONTEXT.md': ['stream://localhost'],
  'docs/RC_AUDIT.md': ['Accuracy note (2026-10-05'],
  'docs/TRD.md': ['Accuracy note (2026-10-05'],
  'docs/PRD.md': ['Accuracy note (2026-10-05'],
  'docs/operations/CI_AND_RELEASE.md': ['Accuracy note (2026-10-05'],
  'docs/app-flow.html': ['Accuracy note (2026-10-05'],
  'docs/memory.md': ['derive_subsonic_token'],
};

describe('docs do not repeat claims reconciled in ticket 41', () => {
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
});
