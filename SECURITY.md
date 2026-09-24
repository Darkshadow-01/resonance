# Security Policy

## Beta Notice

Resonance is in beta. Features may change. Report security issues responsibly — do not open public GitHub issues.

This document describes the security properties of Resonance as verified in the source tree. It does **not** claim Resonance is “secure”; it states what is implemented and what is not.

## Threat model (summary)

Resonance is a desktop/mobile client for a user-controlled Navidrome/Subsonic server. It assumes:

- The Navidrome server is trusted by the user (or at least not actively hostile beyond normal server bugs).
- The local OS account and keychain are trusted.
- The webview only loads bundled app assets (CSP `default-src 'self'` for scripts).

It does **not** defend against: a compromised local OS user, a malicious Navidrome server that serves malicious media/JS (media is loaded as media, not as script), or physical access to an unlocked machine.

## Authentication

Resonance uses the standard Subsonic token auth protocol: `token = MD5(password + salt)`. The salt is 16 characters of cryptographic randomness (rejection-sampled from `crypto.getRandomValues`). MD5 is weak but mandated by the Subsonic API; the client cannot upgrade without protocol changes.

The raw password is **never** stored. Only the MD5 token, salt, username, and server URL persist, stored in the OS keychain via `tauri-plugin-secure-storage` (Linux: Secret Service, macOS: Keychain, Windows: Credential Manager; Android Keystore-backed plugin storage).

**Replayability:** anyone who obtains `u`, `t`, and `s` (from a cleartext HTTP capture, a shared screenshot, or a leaked keychain export) can authenticate as that user until the server rotates the password. Treat the triple like a password.

## Network Security

- All Subsonic API calls go to the user-configured server URL only.
- HTTP redirects are limited to **3 hops**, **same host only** (SSRF hardening in the Subsonic client, download manager, and cover cache).
- No telemetry, analytics, or crash reporting.
- Login rate limiting operates on the **Rust-side `ping_server` IPC command** (authoritative): 3 failed attempts trigger a 30-second lockout; resets when the application restarts. Rate limiting does not replace server-side rate limiting on the Navidrome server.
- **HTTPS policy:** HTTP (cleartext) login requires explicit confirmation: a single confirm for private/local hosts (RFC1918, loopback, link-local, `.local`/`.lan`/`.internal`), and a **typed hostname confirmation** for public hosts. The choice is persisted as `allowInsecure` in secure storage. An opt-in **“Require HTTPS”** preference (Settings → Security, `localStorage`, default **off**) blocks HTTP login entirely when enabled.
- **Android:** release builds use `network_security_config` with `cleartextTrafficPermitted="false"` (HTTPS only). Debug builds override with cleartext allowed for LAN testing. `android:allowBackup="false"` so keychain/app data are not included in Android auto-backup.
- Auth-related probing (`pingServer`) goes through Rust IPC — the webview never constructs auth-bearing URLs for connectivity checks. Subsonic server error messages are mapped to fixed client-side strings by error code; the frontend never receives raw `server_msg`.
- Persisted queue state (`QueuedTrackDto`) is **credential-free** — stream URLs with `u`/`t`/`s` are minted at play time and never written to disk. A one-shot migration strips legacy URLs on open.
- Frontend error text is passed through `redactAuthInText` / `sanitizeErrorMessage` before toast or `console.error` (strips `u`/`t`/`s`/`token`/`password`/`salt` query-style params).
- Media streams are loaded by the webview `<audio>` element (or native audio plugin). Cover art uses the local `cover://` custom protocol in Tauri: the webview never holds Subsonic credentials for images; Rust mints the signed `getCoverArt` URL from `AuthState` and serves from an LRU disk cache (`app_cache_dir/covers/`, 100 MB cap).
- Server-controlled IDs (`track_id`, `album_id`, `playlist_id`, `star` ids, `download` id) are **percent-encoded** when appended to Subsonic query strings so a malicious id cannot inject extra parameters (`&u=…`, `&f=…`).
- Frontend `buildSubsonicUrl` still exists for HTML5 stream URLs (media element cannot go through IPC without a full streaming proxy). Those URLs live in memory / `<audio src>` only; they are not persisted. Non-Tauri test fallback for cover art also builds a credentialed URL.

## Content Security Policy

Source of truth: `src-tauri/tauri.conf.json` (`app.security.csp`):

```
default-src 'self';
connect-src 'self' http: https:;
media-src http: https: blob:;
img-src 'self' http: https: data: cover:;
style-src 'self' 'unsafe-inline';
script-src 'self';
frame-ancestors 'none';
object-src 'none'
```

- `connect-src 'self' http: https:` — webview can make HTTP **and** HTTPS requests. HTTP is intentional for LAN Navidrome; login is gated by the confirmation flow above. Auth probing still goes through Rust IPC.
- `media-src http: https: blob:` — audio streams require HTTP and HTTPS (same LAN-HTTP rationale).
- `style-src` includes `'unsafe-inline'` — required by Tauri/SvelteKit; cannot use nonces in this setup.
- `script-src 'self'` — no inline scripts, no `eval`.

## Data Storage

- **Library metadata:** Local SQLite (artist/album/track/playlist data, sync state). No credentials. File mode `0600` on Unix (DB + WAL/SHM sidecars).
- **Queue state:** SQLite `queue_state.track_json` — track id/metadata only; **no stream URLs or auth params**.
- **Downloads:** OS cache directory (`~/.cache/resonance/downloads/`). Directory `0700`, files `0600` on Unix.
- **Cover cache:** OS cache directory `covers/`. Path traversal rejected for cover ids (`CWE-22` guards).
- **Preferences:** `localStorage` only (volume, speed, bitrate, crossfade, ReplayGain, require-HTTPS, scrobble toggle, restore-queue). No credentials.

## Deletion

Settings → Storage → **Delete All Data**:

1. Rust `wipe_all_data`: clears downloads, `track_downloads`, `queue_state`, `scrobble_queue`, `playlist_tracks`, `playlists`, `tracks`, `albums`, `artists`, `sync_state`, cover cache.
2. Frontend `clearAllServers()`: removes keychain `servers` / `active_server_id` and legacy flat keys.
3. `localStorage.clear()`.
4. In-memory auth state cleared; Rust `AuthState` set to empty strings.

**Not wiped by the button:** Android/iOS keychain entries beyond what the plugin removes, OS-level backups taken earlier, and files the user copied out of the download folder manually.

## Known Limitations

- Rate limiter resets on application restart.
- `unsafe-inline` for styles in CSP (Tauri/SvelteKit constraint).
- MD5 token auth is protocol-mandated; cannot be replaced client-side.
- No certificate pinning — system CA store only (appropriate for self-hosted servers with custom CAs).
- Media streams go through the webview, not Rust IPC; credential-bearing stream URLs exist in memory while playing.
- HTTP login remains available after explicit confirmation unless “Require HTTPS” is enabled (default off for homelab UX).
- Rate limiting does not replace Navidrome’s own lockout.

## Build Security

- Devtools disabled in production (`devtools: false`).
- Minimal Tauri capabilities: `core:default`, `opener:default`, `secure-storage:default`, `native-audio:default`.
- Rust: `unsafe_code = "forbid"`, clippy warnings enforced in CI.
- TypeScript: strict mode with `noUncheckedIndexedAccess`.
- Dependencies pinned via `Cargo.lock` and `package-lock.json`. CI runs `npm audit --audit-level=high` and `cargo audit`.
- Release installers: publish `SHA256SUMS` next to artifacts (see `RELEASE.md`). Code signing via env-based secrets (not in repo).

## Supported versions

During the beta period, only the latest published beta receives active security fixes. Users should update to the latest beta before reporting or investigating a security issue.

## Reporting a vulnerability

Please report suspected security vulnerabilities privately rather than opening a public issue. Use the repository's configured private vulnerability-reporting mechanism or the security contact listed by the maintainers.

Include:

- Resonance version and platform.
- A concise description of the issue.
- Reproduction steps or a minimal proof of concept.
- Relevant logs or screenshots with passwords, tokens, server URLs containing credentials, and other secrets removed.
- The potential security impact.

We aim to acknowledge reports within 7 calendar days. Response and remediation timelines may vary depending on severity, reproducibility, and maintainer availability.
