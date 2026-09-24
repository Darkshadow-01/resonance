# Security Policy

## Beta Notice

Resonance is in beta. Features may change. Report security issues responsibly — do not open public GitHub issues.

## Authentication

Resonance uses the standard Subsonic token auth protocol: `token = MD5(password + salt)`. The salt is 16 characters of cryptographic randomness. MD5 is weak but mandated by the Subsonic API; the client cannot upgrade without protocol changes.

The raw password is **never** stored. Only the MD5 token, salt, username, and server URL persist, stored in the OS keychain via `tauri-plugin-secure-storage` (Linux: Secret Service, macOS: Keychain, Windows: Credential Manager).

## Network Security

- All Subsonic API calls go to the user-configured server URL only.
- HTTP redirects are limited to **3 hops**, **same host only** (SSRF hardening in both the Subsonic client and the download client).
- No telemetry, analytics, or crash reporting.
- Login rate limiting operates on the **Rust-side `ping_server` IPC command** (authoritative): 3 failed attempts trigger a 30-second lockout; resets when the application restarts. There is **no separate `sessionStorage` counter** in the login page.
  Rate limiting does not replace server-side rate limiting on the Navidrome server.
- HTTP (cleartext) login is allowed only after explicit user confirmation: a single confirm for private/local hosts (RFC1918, localhost, `.local`), and a **typed hostname confirmation** for public hosts. The choice is persisted as `allowInsecure` in secure storage.
- Auth-related server probing (`pingServer`) goes through Rust IPC — the webview never constructs or handles auth-bearing URLs for server connectivity checks. Subsonic server error messages are mapped to fixed client-side strings by error code; the frontend never receives raw `server_msg` from the server.
- Persisted queue state (`QueuedTrackDto`) is **credential-free** — stream URLs with `u`/`t`/`s` query params are minted at play time and never written to disk. A one-shot migration strips legacy URLs on open.
- An opt-in **"Require HTTPS"** preference (Settings → Security, stored in `localStorage`, default off) blocks HTTP login when enabled; the login page shows a fixed error directing the user to Settings.
- Media streams are loaded directly by the webview via `<audio>` elements. Cover art is loaded via the local `cover://` custom protocol: the webview never holds Subsonic credentials for images; Rust mints the signed `getCoverArt` URL from `AuthState` and serves from an LRU disk cache (`app_cache_dir/covers/`, 100 MB cap).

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

- `connect-src 'self' http: https:` — the webview can make HTTP **and** HTTPS requests. HTTP is intentional: many self-hosted Navidrome servers run on LAN over cleartext HTTP; login is gated by the confirmation flow above. Auth-related probing is still routed through Rust IPC for credential isolation.
- `media-src http: https: blob:` — audio streams loaded via `<audio>` elements require HTTP and HTTPS (same LAN-HTTP rationale).
- `unsafe-inline` for styles — required by Tauri/SvelteKit; cannot use nonces in this setup.

## Data Storage

- **Library metadata:** Local SQLite (artist/album/track/playlist data, sync state). No credentials.
- **Queue state:** SQLite `queue_state.track_json` — track id/metadata only; **no stream URLs or auth params**.
- **Downloads:** OS cache directory (`~/.cache/resonance/downloads/`). Filesystem permissions apply.

## Known Limitations

- The Rust-side rate limiter resets on application restart. It does not replace server-side rate limiting on the Navidrome server.
- `unsafe-inline` in CSP for styles is a known Tauri tradeoff.
- MD5 token auth is protocol-mandated; cannot be replaced client-side.
- No certificate pinning — relies on system CA store (appropriate for self-hosted servers).
- Media streams and cover art are fetched directly by the webview, not through Rust IPC.
- HTTP login is allowed for self-hosted LAN servers after explicit confirmation; an opt-in **"Require HTTPS"** preference (Settings → Security, default off) blocks HTTP login entirely when enabled.

## Build Security

- Devtools disabled in production.
- Minimal Tauri capabilities: `core:default`, `opener:default`, `secure-storage:default`, `native-audio:default`.
- Rust: `unsafe_code = "forbid"`, clippy warnings enforced.
- TypeScript: strict mode with `noUncheckedIndexedAccess`, `noFallthroughCasesInSwitch`.
- Dependencies pinned via `Cargo.lock` and `package-lock.json`. CI runs `npm audit --audit-level=high` and `cargo audit` on every pull request and push to main.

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
