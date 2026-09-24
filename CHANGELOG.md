# Changelog

All notable changes to Resonance are documented here.

## [Unreleased]

### Added

- Settings → Storage → **Delete All Data**: wipes local library DB, queue, pending scrobbles, downloads, cover cache, saved servers (keychain), and preferences, then signs out.
- Opt-in **Require HTTPS** preference (Settings → Security, default off): blocks HTTP login when enabled.
- **Playlist CRUD** against the server: create, rename, delete playlists; add/remove tracks (UI on playlists list, playlist detail, and TrackRow context menu).
- **`getStarred2` sync**: server-side favorites reconcile into local `starred` flags during full sync (non-fatal on failure).
- **Artist pagination**: `get_all_artists` with `limit`/`offset` (matches album pagination).
- OpenSubsonic **`getOpenSubsonicExtensions`** discovery (IPC command + frontend wrapper).
- Filesystem permissions tightened to `0600`/`0700` for DB, downloads, and cover cache.

### Changed

- Playback re-resolves stream URLs at play time (`resolvePlayUrl`) and at crossfade start; skips `file://` and falls back on empty/throw — queue state stays credential-free.
- Search page uses a generation counter so stale FTS responses cannot overwrite fresh results.
- Login shows a clear error when storage save fails (credentials may not persist).
- Home labels adjusted to match actual data sources (no "for you" claim over random picks).
- Server-controlled entity IDs are percent-encoded in Subsonic query strings (download, getAlbum, getPlaylist, star/unstar).
- Frontend error text is scrubbed of Subsonic auth params (`u`/`t`/`s`) before toast/console (`redactAuthInText` / `sanitizeErrorMessage`).
- Android release network security config sets `cleartextTrafficPermitted="false"`; debug builds keep cleartext for LAN testing. `android:allowBackup="false"`.
- `RELEASE.md` documents SHA-256 checksum publishing for release artifacts.

### Fixed

- Identity/docs cleanup: LICENSE, CONTRIBUTING, Android `strings.xml`, `.env.example`, `package.json` name consistency.
- SECURITY.md, PRIVACY.md, PRD, PHASE_1_SPEC, and `memory/architecture.md` now match the codebase (Require HTTPS, command count, test counts, no phantom `error.ts`).
- SECURITY.md / PRIVACY.md rewritten from verified source (Android cleartext, backup flag, ID encoding, error redaction, wipe scope).

### Known limitations (still open)

- `getArtistInfo2` (artist bio) and `getSong` (standalone track detail) are documented in TRD but not wired; artist page uses local album data only.
- No unified frontend `error.ts`; UI catch blocks use `e instanceof Error` + Rust-side `user_facing_*` maps.
- MPRIS / OS media keys not wired (`media_session.ts` note).
- Log export UI not implemented.

## [0.1.0-beta.1] — 2026-09-11

First public beta release of Resonance.

### Added

- SvelteKit desktop music client built with Tauri and Rust.
- Offline playback and download management.
- SQLite and FTS5 library search.
- Subsonic authentication and server synchronization.
- Queue persistence and playback preferences.
- Playwright E2E specifications, currently not executed in CI.

### Changed

- Authentication probing now goes through Rust Tauri IPC.
- New Subsonic logins use 16-character salts.
- Metadata responses are limited before JSON deserialization.
- FTS5 search input is sanitized and bounded.
- CI dependency audits fail on high-severity vulnerabilities.
- Security documentation now reflects actual network and capability behavior.

### Fixed

- Production builds no longer fail on dynamic routes.
- Clippy warnings and duplicated lint attributes were removed.
- Dynamic star/unstar table selection now uses an explicit allowlist.
- Repository formatting is consistent with the project configuration.

### Security

- SEC-01: Added client-side login rate limiting: three failed attempts trigger a 30-second lockout.
- SEC-02: Moved authentication-related server probing from webview `fetch()` to Rust IPC.
- SEC-03: Sanitized and bounded FTS5 search input.
- SEC-04: Increased newly generated authentication salts from 6 to 16 characters.
- SEC-05: Fixed production build failures affecting dynamic routes.
- SEC-06: Resolved Clippy failures and removed misleading/dead assertions.
- SEC-07: Corrected security documentation so CSP, capabilities, networking, rate limiting, and audit behavior are accurately described.

### Known limitations

- Login rate limiting is authoritative Rust-side (in-memory on `ping_server`, 3 failures → 30s lockout, resets on app restart); it can be bypassed by a local attacker and does not replace server-side rate limiting.
- Media and cover-art requests may use webview networking by design; authentication-related probing uses Rust IPC.
- Playwright E2E specifications exist but are not yet executed in CI.
- The project is an early public beta and may contain undiscovered defects.
