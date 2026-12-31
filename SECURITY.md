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
- Login rate limiting operates on the **Rust-side `ping_server` IPC command** (authoritative): 3 failed attempts trigger a lockout that starts at 30 seconds and backs off exponentially (60s, 120s, … capped at 15 minutes). The failure/lockout schedule is persisted in the local SQLite `rate_limit_state` table, so it **survives application restarts** (a temporary in-memory fallback is used only if that table cannot be opened). Rate limiting does not replace server-side rate limiting on the Navidrome server.
- **HTTPS policy:** a **public** host over plain HTTP is refused at login. The **“Require HTTPS”** preference (Settings → Security, `localStorage`) is **on by default**; turning it off does not downgrade anything silently — a public `http://` login then requires typing the hostname on every attempt. Loopback and LAN hosts (RFC1918, loopback, link-local, ULA, `.local`/`.lan`/`.internal`/`.home.arpa`) are never blocked by the preference: they take a one-time cleartext confirmation before credentials are sent, persisted **per server** as `allowInsecure` in secure storage next to the credentials (survives restarts; withdrawable in Settings → Security without signing out). Host classification parses the URL and fails closed: anything unrecognised counts as public. While the active connection is cleartext, the persistent amber indicator in the shell stays visible.
- **Android:** release builds use `network_security_config` with `cleartextTrafficPermitted="false"` (HTTPS only). Debug builds override with cleartext allowed for LAN testing. `android:allowBackup="false"` so keychain/app data are not included in Android auto-backup.
- Auth-related probing (`pingServer`) goes through Rust IPC — the webview never constructs auth-bearing URLs for connectivity checks. Subsonic server error messages are mapped to fixed client-side strings by error code; the frontend never receives raw `server_msg`.
- Persisted queue state (`QueuedTrackDto`) is **credential-free** — stream URLs with `u`/`t`/`s` are minted at play time and never written to disk. A one-shot migration strips legacy URLs on open.
- Frontend error text is passed through `redactAuthInText` / `sanitizeErrorMessage` before toast or `console.*` logging (strips `u`/`t`/`s` and `password`/`token`/`salt`/`auth` in query, comma/semicolon, JSON, and quoted forms; `Authorization`/`Proxy-Authorization`/`Cookie`/`Set-Cookie` header values; and URL userinfo).
- Media streams are loaded by the desktop Rust engine (symphonia decode, cpal output), with the webview `<audio>` element as the device-open fallback, or by the native audio plugin on mobile. Cover art uses the local `cover://` custom protocol in Tauri: the webview never holds Subsonic credentials for images; Rust mints the signed `getCoverArt` URL from `AuthState` and serves from an LRU disk cache (`app_cache_dir/covers/`, 100 MB cap).
- Server-controlled IDs (`track_id`, `album_id`, `playlist_id`, `star` ids, `download` id) are **percent-encoded** when appended to Subsonic query strings so a malicious id cannot inject extra parameters (`&u=…`, `&f=…`).
- Frontend `buildSubsonicUrl` still exists, but the direct server URLs it mints are **blocked by `media-src`** (see Content Security Policy): the webview cannot load `http(s)://` media at all. The HTML fallback plays the credential-free `stream://` protocol instead; non-Tauri test fallback for cover art still builds a credentialed URL (tests only, outside the webview/CSP).

## Native Rust Core & Android Shell

- The Rust core refuses public plain HTTP; loopback/LAN HTTP requires a per-server `allowInsecure` acknowledgement persisted in SQLite, with a persistent cleartext indicator. Release Android manifests use `cleartextTrafficPermitted="false"`; debug builds override this for local testing.
- Subsonic requests from Rust enforce max 3 same-host redirects and refuse HTTPS→HTTP downgrade. Cover art is fetched by Rust into a local cache and handed to Kotlin/Coil as credential-free `file://` URIs; Kotlin never holds credentialed Subsonic URLs.
- Android credentials live in Keystore-backed encrypted storage; read/restore errors are surfaced. Native login lockout allows 3 attempts then backoff 30 s → 60 s → … capped at 15 minutes, persisted durably.
- Outbox: standard Subsonic has no idempotency key. Explicitly idempotent mutations may retry after transient failures; non-idempotent playlist mutations are marked failed on ambiguous responses rather than blindly retried (protocol limitation).
- Native downloads are verified against server metadata (size and SHA-256 when advertised) before atomic promotion; the persisted download cap defaults to 10 GiB with pin protection and LRU eviction.

## Content Security Policy

Source of truth: `src-tauri/tauri.conf.json` (`app.security.csp`), quoted byte-for-byte:

```
default-src 'self'; connect-src 'self' ipc: http://ipc.localhost; media-src 'self' blob: file: data: stream: cover:; img-src 'self' data: cover:; font-src 'self'; style-src 'self' 'unsafe-inline'; script-src 'self'; frame-ancestors 'none'; object-src 'none'
```

- `connect-src 'self' ipc: http://ipc.localhost` — same-origin fetches plus Tauri's IPC endpoints, nothing else. The webview makes **no server-origin `fetch()`** at all: every Subsonic call goes through Rust `invoke` (a regression test scans production sources for cross-origin `fetch()` and fails on any).
- `media-src 'self' blob: file: data: stream: cover:` — **no arbitrary-host media egress.** When the webview is the audio path, playback sources are local downloads (`file://`), the credential-free `stream://` protocol (Rust signs and proxies the server stream), `blob:`/`data:` in-memory sources, and same-origin assets. The legacy frontend path that mints direct `http(s)://…/rest/stream` URLs (`buildSubsonicUrl` → `<audio src>`) is deliberately **blocked by this directive** — it existed only because the media element could not go through IPC without a streaming proxy, which is exactly what `stream://` is.
- `img-src 'self' data: cover:` — cover art loads exclusively through the credential-free `cover://` protocol in Tauri; `data:` covers inline artwork; `'self'` covers bundled assets (favicon, fallback art). Server-provided artist images on **arbitrary external hosts** (`getArtistInfo2` → `image_url`, typically a last.fm CDN URL) cannot be loaded as plain `http(s)` images — they are routed through the `cover://localhost/remote?url=…` proxy, where Rust validates the target (http/https only; the configured server's own host or a public IP — no SSRF into the local network), fetches it with redirects off, sniffs the bytes as an image, and caches it briefly; failures fall back to cover art or the letter/icon fallback.
- `style-src` includes `'unsafe-inline'` — required by Tauri/SvelteKit; cannot use nonces in this setup.
- `script-src 'self'` — no inline scripts, no `eval`.
- `frame-ancestors 'none'`; `object-src 'none'`.

**Why this is static:** Tauri's `app.security.csp` is a build-time constant — the config format has no placeholder or function for the user's server origin (feature request: tauri-apps/tauri#3533). Tauri 2 *does* support rewriting the CSP response header per webview at runtime (`WebviewBuilder::on_web_resource_request` mutating the `Content-Security-Policy` header, per the `WebviewBuilder` rustdoc), but that hook lives in Rust and is **not yet implemented** here. Until it is, the policy above names **no remote hosts at all**, so webview media/image egress is limited to Resonance's own custom protocols regardless of which server is configured — that is the trade: a static CSP cannot allow “only the configured server”, so it allows none. `src/lib/services/__tests__/csp.test.ts` pins the exact string above and fails if `SECURITY.md` drifts from `tauri.conf.json`.

## Data Storage

- **Credentials (per server: username, token, salt):** the **OS keyring** — Secret Service (D-Bus) on Linux, Keychain on macOS, Credential Manager on Windows — through `tauri-plugin-secure-storage`. This is the app's entire credential surface (nothing else stores a secret), so the dependency is pinned exactly and audited in [`docs/adr/0010-secure-storage-dependency.md`](docs/adr/0010-secure-storage-dependency.md); the app never writes these to a file. A keychain read that fails is reported as a failure, never as "signed out".
- **Library metadata:** Local SQLite (artist/album/track/playlist data, sync state). No credentials. File mode `0600` on Unix (DB + WAL/SHM sidecars).
- **Queue state:** SQLite `queue_state.track_json` — track id/metadata only; **no stream URLs or auth params**.
- **Downloads:** defaults to the OS cache directory (`~/.cache/resonance/downloads/` on Linux); the folder is configurable in Settings → Storage. Directory `0700`, files `0600` on Unix. Global size cap (default 10 GB, configurable in Settings → Storage) and retention TTL (default 30 days, configurable) are enforced by the Rust download manager; download records are scoped per server.
- **Cover cache:** OS cache directory `covers/`. Path traversal rejected for cover ids (`CWE-22` guards).
- **Preferences:** `localStorage` only (volume, speed, bitrate, crossfade, ReplayGain, require-HTTPS — **on** by default, scrobble toggle — **off** by default, restore-queue, `wifi_only_downloads`, and non-sensitive onboarding/tour/demo flags such as step/path/status and `resonance.demo_mode`). No credentials or screen contents; built-in demo credentials are fixed public fixtures kept virtual/in-memory and never persisted.
- **Multi-server isolation:** all row-scoped tables carry a `server_id` and every read/write filters on the active server (see `docs/adr/0003-server-id-column-scoping.md`). Pre-upgrade rows are adopted by the first server activated after the upgrade.

## Deletion

Settings → Storage → **Delete All Data**:

1. Rust `wipe_all_data`: clears downloads, `track_downloads`, `queue_state`, `scrobble_queue`, `offline_mutations`, `rate_limit_state`, `playlist_tracks`, `playlists`, `tracks`, `albums`, `artists`, `sync_state`, cover cache.
2. Frontend `clearAllServers()`: removes keychain `servers` / `active_server_id` and legacy flat keys.
3. `localStorage.clear()`.
4. In-memory auth state cleared; Rust `AuthState` set to empty strings.

**Not wiped by the button:** Android/iOS keychain entries beyond what the plugin removes, OS-level backups taken earlier, and files the user copied out of the download folder manually.

## Known Limitations

- Login lockouts back off exponentially (30 s → 15 min cap) and persist across restarts in local SQLite; an attacker with local file access could clear that table.
- `unsafe-inline` for styles in CSP (Tauri/SvelteKit constraint).
- The CSP is **static** (`tauri.conf.json`): it cannot allow “only the configured server”, so it allows **no** remote media/image hosts at all. Direct server-origin `<audio>` playback and plain `http(s)` `<img>` sources are blocked by design; playback goes through `stream://`, and externally hosted artist images go through the validated `cover://localhost/remote` proxy (a runtime CSP hook via `WebviewBuilder::on_web_resource_request` remains unimplemented).
- MD5 token auth is protocol-mandated; cannot be replaced client-side.
- No certificate pinning — system CA store only (appropriate for self-hosted servers with custom CAs).
- The webview plays credential-free `stream://` URLs — `u`/`t`/`s` never appear in a media URL, the DOM, or the persisted queue — the salt/token pair itself lives in JS memory only for the session and in the OS keychain at rest — but the **native mobile player** (which cannot resolve custom protocols) asks Rust for a direct credentialed URL via `mint_stream_url`, so that URL exists in the native player process while playing.
- HTTP login to a **public** host is refused while “Require HTTPS” is on (the default); loopback/LAN hosts stay reachable after the one-time per-server confirmation, and every cleartext session keeps the persistent indicator.
- Rate limiting does not replace Navidrome’s own lockout.
- Cover-art cache is shared across servers (not scoped by `server_id`): a rare ID collision between two servers can show wrong art until it is evicted or re-fetched — cosmetic only.
- Databases migrated from single-server versions adopt their legacy rows into whichever server is activated first after the upgrade.

## Build Security

- Devtools disabled in production (`devtools: false`).
- Minimal Tauri capabilities: `core:default`, `secure-storage:default`, `native-audio:default`, `updater:default`, `process:allow-restart`.
- Rust: `unsafe_code = "forbid"`; `clippy -- -D warnings` is a CI job (`ci.yml`), which has never executed against a remote — no origin is configured, so treat local runs as the current gate.
- TypeScript: strict mode with `noUncheckedIndexedAccess`.
- Dependencies pinned via `Cargo.lock` and `package-lock.json`. `.github/workflows/ci.yml` runs web type-check/build and Playwright E2E, Android debug APK build and emulator instrumentation, Rust fmt/clippy/tests for the desktop and native workspaces, advisory performance jobs, and an optional live Navidrome integration. It does **not** currently define `npm audit`, `cargo audit`, or `cargo-deny` jobs; run audits manually before release. The one dependency that holds credentials — `tauri-plugin-secure-storage` — is additionally pinned **exactly** and reviewed in [ADR-0010](docs/adr/0010-secure-storage-dependency.md).
- Release artifacts: `.github/workflows/release.yml` emits `SHA256SUMS.txt` over the build artifacts and publishes the signed updater manifest (`latest.json`) on a `v*` tag. The update channel is signed (minisign, pinned in `tauri.conf.json`); the binaries themselves are **not code-signed**. See `RELEASE.md`.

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
