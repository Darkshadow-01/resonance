# Changelog

All notable changes to Resonance are documented here.

## [Unreleased]

No unreleased changes.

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
