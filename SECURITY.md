# Security Policy

## Beta Notice

Aurora is currently in beta. While we've implemented security best practices, please be aware:

- Features may change between versions
- Some rough edges may exist
- Please report security issues responsibly

## Reporting a Vulnerability

If you discover a security vulnerability in Aurora, please report it responsibly:

1. **Do not** open a public GitHub issue for security vulnerabilities.
2. Email [security@example.com] (replace with maintainer email) or open a private security advisory on GitHub.
3. Include: description of the vulnerability, steps to reproduce, and potential impact.
4. You should receive a response within 72 hours.

## What Data Aurora Stores

### Credentials (OS Keychain)

- Server URL, username, MD5 token, and salt are stored in the OS keychain via `tauri-plugin-secure-storage`:
  - **Linux:** Secret Service (GNOME Keyring / KDE Wallet)
  - **macOS:** Keychain
  - **Windows:** Credential Manager
- The raw password is **never** stored. Only the MD5 token and salt persist after login.

### Library Metadata (Local SQLite)

- Artist names, album titles, track info, playlist names, starred/favorite status.
- Sync timestamps for delta sync.
- Download status and file paths.
- **No credentials or tokens** are stored in SQLite.

### Downloaded Audio Files

- Stored in the OS cache directory (`~/.cache/resonance/downloads/` on Linux).
- Standard filesystem permissions apply.

## Network Communications

- All Subsonic API calls go to the user-configured server URL only.
- No telemetry, analytics, or crash reporting is sent anywhere.
- No third-party services are contacted (unless the user explicitly enables ListenBrainz scrobbling in a future version).

## Subsonic Authentication

Aurora uses the standard Subsonic token authentication protocol:

- `token = MD5(password + salt)`
- The token and salt are sent as `t` and `s` query parameters on every API request.
- **MD5 is cryptographically weak**, but this is mandated by the Subsonic API protocol. The client cannot upgrade this without protocol changes from the server side.
- The salt prevents rainbow-table attacks on the raw MD5 hash.
- HTTPS is strongly recommended to protect tokens in transit.

## Build Security

- Devtools are disabled in production builds.
- CSP (Content Security Policy) restricts network access to `https:` endpoints only.
- Minimal Tauri capabilities: only `core:default`, `opener:default`, and `secure-storage:default`.
- No broad filesystem, shell, or HTTP permissions are granted to the webview.

## Dependency Management

- Rust dependencies are pinned in `Cargo.lock`.
- npm dependencies use semver ranges with `package-lock.json` pinning.
- Run `cargo audit` and `npm audit` regularly to check for known vulnerabilities.
