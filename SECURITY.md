# Security Policy

## Beta Notice

Aurora is in beta. Features may change. Report security issues responsibly — do not open public GitHub issues.

## Authentication

Aurora uses the standard Subsonic token auth protocol: `token = MD5(password + salt)`. The salt is 16 characters of cryptographic randomness. MD5 is weak but mandated by the Subsonic API; the client cannot upgrade without protocol changes.

The raw password is **never** stored. Only the MD5 token, salt, username, and server URL persist, stored in the OS keychain via `tauri-plugin-secure-storage` (Linux: Secret Service, macOS: Keychain, Windows: Credential Manager).

## Network Security

- All Subsonic API calls go to the user-configured server URL only.
- No telemetry, analytics, or crash reporting.
- Login rate limiting operates at two layers:
  - **Rust-side (authoritative):** In-memory rate limiter on the `ping_server` IPC command. 3 failed attempts trigger a 30-second lockout. Resets when the application restarts.
  - **Client-side (UI convenience):** `sessionStorage`-based counter in the login page. 3 failed attempts show a lockout message. Resets when the app window is closed.
    Neither layer replaces server-side rate limiting on the Navidrome server.
- Aurora shows a warning when connecting over HTTP but does not currently provide a persistent "Require HTTPS" setting. HTTPS enforcement is planned work. Users should prefer HTTPS whenever their server supports it.
- Auth-related server probing (`pingServer`) goes through Rust IPC — the webview never constructs or handles auth-bearing URLs for server connectivity checks. Subsonic server error messages are sanitized; the frontend always receives a generic "Authentication failed" message.
- Media streams and cover art are loaded directly by the webview via `<audio>` and `<img>` elements — these do not go through Rust IPC, as they require no credential handling beyond the Subsonic query params.

## Content Security Policy

```
default-src 'self';
connect-src 'self' https:;
media-src https: blob:;
img-src 'self' https: data:;
style-src 'self' 'unsafe-inline';
script-src 'self';
frame-ancestors 'none';
object-src 'none'
```

- `connect-src 'self' https:` — the webview can make HTTPS requests (required for media streams via `<audio>` elements). Auth-related probing is routed through Rust IPC for credential isolation.
- `media-src https:` — audio streams loaded via `<audio>` elements require this.
- `unsafe-inline` for styles — required by Tauri/SvelteKit; cannot use nonces in this setup.

## Data Storage

- **Library metadata:** Local SQLite (artist/album/track/playlist data, sync state). No credentials.
- **Downloads:** OS cache directory (`~/.cache/resonance/downloads/`). Filesystem permissions apply.

## Known Limitations

- Rate limiters have limited scope: the Rust-side limiter resets on application restart, and the client-side limiter resets when the app window is closed. Neither replaces server-side rate limiting on the Navidrome server.
- `unsafe-inline` in CSP for styles is a known Tauri tradeoff.
- MD5 token auth is protocol-mandated; cannot be replaced client-side.
- No certificate pinning — relies on system CA store (appropriate for self-hosted servers).
- Media streams and cover art are fetched directly by the webview, not through Rust IPC.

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

- Aurora version and platform.
- A concise description of the issue.
- Reproduction steps or a minimal proof of concept.
- Relevant logs or screenshots with passwords, tokens, server URLs containing credentials, and other secrets removed.
- The potential security impact.

We aim to acknowledge reports within 7 calendar days. Response and remediation timelines may vary depending on severity, reproducibility, and maintainer availability.
