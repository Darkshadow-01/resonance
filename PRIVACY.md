# Privacy Policy

Effective date: [date to be added]

> **Note:** This policy describes Resonance's current data practices based on the open-source
> codebase. Maintainers should review this document for the jurisdictions in which Resonance
> is distributed and consult legal counsel where appropriate.

## Scope

This policy applies to Resonance, an open-source Navidrome/Subsonic music client built with
SvelteKit and Tauri. It covers data handled by the application on the user's device.

## Data Resonance Handles

Resonance processes the following categories of data, all of which remain on the user's
device or are transmitted only to the user's own Navidrome server:

- **Server connection details:** The URL, username, and authentication token (MD5 of
  password + salt) for the user's Navidrome server.
- **Library metadata:** Artist, album, track, and playlist information synced from the
  server.
- **Playback state:** Current queue (track ids and metadata only — no stream URLs),
  volume, playback speed, and related preferences.
- **User preferences:** Volume, playback speed, bitrate cap, crossfade, ReplayGain mode,
  scrobble toggle, queue-restore setting, Require-HTTPS toggle.
- **Downloaded media:** Audio files cached locally for offline playback.

## Credentials and Authentication

Resonance authenticates with Navidrome servers using the standard Subsonic token-based
authentication protocol (MD5 password hash plus salt). This protocol is mandated by the
Subsonic/OpenSubsonic API specification.

Credentials are stored through the operating system's secure storage integration
(macOS Keychain, Windows Credential Manager, Linux Secret Service, Android secure storage)
via `tauri-plugin-secure-storage`. They are not stored in SQLite, localStorage, or any
other application-level storage.

The raw password is never persisted. Only the derived MD5 token, salt, username, and
server URL are retained after authentication.

## Network Communication

All network requests are made exclusively to the user-configured Navidrome server.
Resonance does not contact any other network destination.

- **API requests** (library sync, star/unstar, server ping) are routed through the
  Rust backend via Tauri IPC.
- **Media streams** are loaded by the webview audio element (or native audio plugin)
  using authenticated Subsonic URLs built at play time. Those URLs are not written to
  disk; the persisted queue stores track ids and metadata only.
- **Cover art** in the Tauri app is loaded via the local `cover://` protocol; Rust
  fetches images using credentials held only in the Rust process and caches them on disk.

Resonance does not operate any central server, analytics endpoint, or telemetry service.

## Local Storage

Resonance uses the following local storage mechanisms:

- **SQLite database** (in the OS application data directory): Library metadata, sync
  state, queue state, and download records. No credentials are stored in the database.
  On Unix the database files are created with owner-only permissions (`0600`).
- **OS secure storage** (keychain): Authentication credentials (token, salt, username,
  server URL) and the optional `allowInsecure` flag for confirmed HTTP servers.
- **localStorage** (webview): Non-sensitive playback and security preferences only
  (volume, playback speed, bitrate, crossfade, ReplayGain, scrobble, restore-queue,
  require-HTTPS). No credentials.
- **Filesystem** (OS cache directory): Downloaded audio files and cover-art cache.
  Owner-only directory/file permissions on Unix.

## Downloads and Cached Media

Downloaded audio files are stored in the OS cache directory (e.g.,
`~/.cache/resonance/downloads/` on Linux). Files are managed by an LRU eviction policy
with a configurable maximum cache size (default: 5 GB).

Downloaded files remain on the user's device until:

- The user explicitly deletes them through the application.
- The user clears the cache through the Settings page.
- LRU eviction removes them when the cache exceeds its size limit.

## Playback and Listening Activity

Listening activity (play counts, scrobbling) may be reported to the user's Navidrome
server as part of the standard Subsonic protocol when the user plays tracks. This
behavior is controlled by the server's configuration and the in-app scrobble toggle,
not by Resonance.

Resonance does not independently track, record, or transmit listening activity to any
third party.

## Telemetry and Analytics

Resonance does not include any telemetry, analytics, crash reporting, or usage tracking.
No data is sent to the developers or any third-party service.

## Third-Party Services

Resonance does not integrate with any third-party analytics, advertising, or tracking
services. The only external communication is with the user's own Navidrome server.

## Data Retention

All data is retained locally on the user's device. There is no cloud synchronization,
no remote backup, and no server-side data storage by Resonance.

- Credentials persist in the OS keychain until the user signs out or removes the server.
- Library metadata persists in the local SQLite database until the user clears the
  application data.
- Downloaded files persist until deleted by the user or evicted by the cache policy.
- Preferences persist in localStorage until the user clears browser/webview data or uses
  **Delete All Data**.

## Deletion and User Controls

Users can control their data through the following actions:

- **Sign out:** Clears credentials for the active server from the OS keychain and resets
  authentication state. Other saved servers remain. Does not automatically delete library
  metadata or downloaded files.
- **Remove server:** Deletes one saved server from the keychain.
- **Clear cache:** Deletes all downloaded audio files and their database records.
- **Delete all data:** Settings → Storage → "Delete All Data" wipes the local library
  database, queue, pending scrobbles, downloads, cover cache, saved servers (keychain),
  and localStorage preferences, then signs you out. This is the complete local wipe button.
- **Uninstall:** Removes the application. Android builds set `allowBackup="false"` so
  auto-backup does not include app data. On desktop OSes, keychain entries and files in
  the data/cache directories may require manual cleanup depending on the operating system.

## Security Safeguards

- Credentials are stored in the OS keychain, not in application-level storage.
- All SQL queries use parameterized statements.
- The Content Security Policy restricts script sources and network destinations.
- Production builds disable browser devtools.
- The Rust codebase forbids unsafe code (`unsafe_code = "forbid"`).
- Rate limiting is applied to failed authentication attempts (resets on app restart).
- Error strings shown in the UI are scrubbed of Subsonic auth query parameters.

See [SECURITY.md](SECURITY.md) for detailed security documentation.

## Children's Privacy

Resonance is not directed at children under 13. It does not knowingly collect information
from children.

## Policy Changes

Changes to this policy will be reflected in the repository and noted in the changelog.

## Contact

Contact: [maintainer contact to be added]

## Legal Review

This privacy policy is provided as a description of Resonance's technical data practices.
It does not constitute legal advice. Maintainers should review this document with
qualified legal counsel for compliance with applicable privacy regulations (such as
GDPR, CCPA, or other regional requirements) before public distribution.
