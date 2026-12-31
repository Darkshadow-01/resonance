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
  scrobble toggle (off by default), queue-restore setting, Require-HTTPS toggle
  (on by default), Wi-Fi-only downloads, and non-sensitive onboarding/tour progress
  flags (step, path, status, replay state).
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

## Insecure (HTTP) Connections

HTTPS is the default and the recommended configuration. In practice that
means:

- **Public hosts refuse plain HTTP by default.** The **Require HTTPS**
  preference (Settings → Security) is on unless the user turns it off, so a
  `http://` URL for a host reachable over the internet is refused before any
  credentials are sent. Turning the preference off does not silently downgrade
  anything: a public `http://` server then requires typing the hostname on
  every attempt, and the cleartext warning still applies.
- **Loopback and LAN hosts need one acknowledgement, not one per attempt.**
  `localhost`, RFC1918 addresses, link-local and ULA addresses, and
  private-DNS names (`.local`, `.lan`, `.internal`, `.home.arpa`) show a
  single confirmation before credentials are sent. The acknowledgement is
  stored per server in the OS keychain as the `allowInsecure` flag, next to
  the credentials, and survives restarts — so a homelab login is not nagged on
  every launch, while a *different* server still is. Signing out or removing
  the server clears it, and Settings → Security can withdraw it on its own
  ("Revoke acknowledgment") without signing the user out.
- Host classification parses the URL rather than matching a string prefix, so
  a capitalised or whitespace-padded `http://` scheme counts as HTTP too, and
  anything the classifier cannot parse is treated as public (fail closed).
- The acknowledgement is only a convenience for the hosts above: while it is
  granted, traffic to that server is still unencrypted, and the indicator
  below stays visible.

While the active connection is cleartext HTTP, the app shell shows a
**persistent amber security indicator**:

- **Where:** in the sidebar above Settings on desktop, and as a chip anchored
  above the bottom navigation pill on mobile. It is rendered only when the
  active connection is actually insecure — an HTTPS session shows nothing.
- **Always visible:** it is shown at rest, never hidden behind hover, and it
  returns every session; dismissing its explanation does not remove it.
- **Accessible:** the control's accessible name states the risk in words
  ("connection to this server is not encrypted (HTTP)"), a polite live region
  announces it to screen readers, and it is keyboard operable (Escape closes
  the explanation and returns focus to the indicator). The indicator is
  derived from both the stored acknowledgement and the server URL scheme, so
  a cleartext server is never shown without it.
- **Explanation and remedy:** activating it opens an explanation of what
  cleartext exposure means (login token, library requests, and listening
  activity readable on the network) and offers an explicit action —
  _Sign out and reconnect with HTTPS_ — which removes that server's saved
  credentials from the keychain and returns to the login screen, where the
  default path is HTTPS.

## Network Communication

Resonance contacts **the Navidrome/Subsonic server the user configured**, and
— only when the server itself supplies an external artist-image URL — the host
of that image (typically a last.fm CDN), through a restricted in-app image
proxy. Nothing else: no analytics endpoint, no font CDN (fonts ship in the
app bundle), no update server, no crash reporter, no tracking API.

- **API requests** (library sync, star/unstar, server ping) are routed through
  the Rust backend via Tauri IPC. The frontend issues no `fetch`/XHR/WebSocket
  calls of its own; the Rust HTTP client only ever builds URLs from the
  configured server address.
- **Artist images** the server points at third-party hosts are fetched by Rust
  through the `cover://localhost/remote?url=…` proxy: `http`/`https` only,
  host restricted to the configured server or a public IP, redirects refused,
  response sniffed for an image, held in memory only briefly. No other
  third-party host is ever contacted.
- **Media streams** are loaded through the credential-free `stream://`
  protocol: Rust mints the authenticated Subsonic URL at play time and serves
  the bytes, so `u`/`t`/`s` never appear in a media URL, the DOM, a log line,
  or the persisted queue. The salt/token pair itself is held in page memory for
  the session and in the OS keychain at rest — never in localStorage, never in
  the SQLite library, never on disk in plaintext. (The native mobile player is
  the single exception: it asks Rust to mint a signed URL for the platform
  player.) The persisted queue stores track ids and metadata only.
- **Cover art** in the Tauri app is loaded via the local `cover://` protocol; Rust
  fetches images using credentials held only in the Rust process and caches them on disk.
- **Web fonts are bundled locally** (`static/fonts/*.woff2`, declared in
  `src/fonts.css`). No request is made to Google Fonts or any other font
  provider — fonts ship with the application.

Resonance does not operate any central server, analytics endpoint, or telemetry service.

## Local Storage

Resonance uses the following local storage mechanisms:

- **SQLite database** (in the OS application data directory): Library metadata, sync
  state, queue state, download records, and the offline mutation backlog (star and
  playlist changes queued while offline until they replay). No credentials are stored
  in the database. On Unix the database files are created with owner-only permissions
  (`0600`). Every row is scoped to a `server_id` (derived from server URL + username),
  so each saved server's library, queue, pending scrobbles, queued mutations, and
  downloads are isolated from the others; queries only ever return the active server's
  data.
- **OS secure storage** (keychain): Authentication credentials (token, salt, username,
  server URL) and the optional `allowInsecure` flag for confirmed HTTP servers.
- **localStorage** (webview): Non-sensitive playback and security preferences only
  (volume, playback speed, bitrate, crossfade, ReplayGain, scrobble, restore-queue,
  require-HTTPS, Wi-Fi-only downloads) plus non-sensitive onboarding/tour/demo flags
  (`resonance.onboarding`, `resonance.tour`, `resonance.demo_mode`: step, path,
  status, replay state, demo-active flag). No server URL, username, or credentials.
  The built-in demo library uses fixed public fixtures and keeps its demo credentials
  virtual/in-memory, so they are never written to localStorage or the OS keychain;
  leaving demo mode (sign-out, server removal, or **Delete All Data**) clears the flag.
- **Filesystem** (OS cache directory by default, or a user-chosen downloads folder): Downloaded audio files and cover-art cache.
  Owner-only directory/file permissions on Unix.

## Downloads and Cached Media

Downloaded audio files are stored in the OS cache directory by default (e.g.,
`~/.cache/resonance/downloads/` on Linux); Settings → Storage lets the user
choose a different downloads folder. Files are managed by a global LRU
eviction policy with a maximum cache size that defaults to 10 GB, shared across
every saved server (each file and its database record are still tracked per
server). The cap is enforced after every completed download: if the total size
of the downloaded files exceeds the limit, the least recently used files are
removed until usage is back under the limit (trimmed to 90% of the cap so
consecutive downloads don't each trigger a pass). Settings → Storage lets the
user change the cap; lowering it evicts immediately.

Downloads also have a **retention period** (default 30 days, configurable in
Settings → Storage): a periodic sweep removes downloaded files older than the
retention window, and their database records with them.

Downloaded files remain on the user's device until:

- The user explicitly deletes them through the application.
- The user clears the cache through the Settings page.
- LRU eviction removes them when the cache exceeds its size limit.
- The retention sweep removes them after the configured number of days.

## Playback and Listening Activity

Listening activity (play counts, scrobbling) may be reported to the user's Navidrome
server as part of the standard Subsonic protocol when the user plays tracks. This
behavior is controlled by the server's configuration and the in-app scrobble toggle,
not by Resonance.

**Scrobbling is opt-in and off by default.** A fresh install does not report plays
anywhere — the now-playing ping and the scrobble submit are both skipped until the
user turns on *Scrobble plays* in Settings. The toggle is stored in localStorage on
the device and can be turned back off at any time; nothing is queued for later
delivery while it is off.

Resonance does not independently track, record, or transmit listening activity to any
third party.

## Native Rust Core & Android Shell

The native Android app shares the same local-only data practices: server URL/username/token/salt are stored in Android Keystore-backed encrypted preferences (rotatable/removable by clearing app data), library/queue/settings/outbox live in the local SQLite database, downloaded audio and cover-art cache live in app-private storage, and preferences (stream quality, ReplayGain mode, download cap, Wi-Fi-only downloads, per-server `allowInsecure`) are stored in SQLite rather than sent anywhere. Non-sensitive onboarding and tour progress flags (step, path, status, replay state) live in app-private SharedPreferences (`resonance_onboarding`, `resonance_tour`); they contain no server URL or username. The built-in Android demo library stores no server credentials: it generates small local WAV demo tracks in app-private storage (`resonance_demo`) and removes them when you exit demo mode. Cover art is fetched by Rust using the server credentials and cached locally; Kotlin receives only local file paths. There is no telemetry or analytics.

## Telemetry and Analytics

Resonance does not include any telemetry, analytics, crash reporting, or usage tracking.
No data is sent to the developers or any third-party service.

## Third-Party Services

Resonance does not integrate with any third-party analytics, advertising, or
tracking services. External communication is limited to the user's own
Navidrome/Subsonic server plus the restricted artist-image proxy described in
*Network Communication* above — both are content the user asked the app to
show, never telemetry.

## Data Retention

All data is retained locally on the user's device. There is no cloud synchronization,
no remote backup, and no server-side data storage by Resonance.

- Credentials persist in the OS keychain until the user signs out or removes the server.
- Library metadata persists in the local SQLite database until the user clears the
  application data.
- Queued offline mutations persist in the local SQLite database until they replay
  successfully, are discarded (server conflict, permanent rejection, retry budget
  exhausted), or are cleared by sign-out, server switch/removal, or **Delete All Data**.
- Downloaded files persist until deleted by the user or evicted by the cache policy.
- Preferences, onboarding/demo progress and tour state persist in localStorage
  (desktop) or app-private SharedPreferences (Android) until the user clears app data
  or uses **Delete All Data** on desktop. Generated Android demo audio persists only
  while demo mode is active and is removed on exit.

## Deletion and User Controls

Users can control their data through the following actions:

- **Sign out:** Clears credentials for the active server from the OS keychain, resets
  authentication state, and discards that server's queued offline mutations. Other
  saved servers remain. Does not automatically delete library metadata, downloaded
  files, or non-sensitive onboarding/tour progress flags.
- **Remove server:** Deletes one saved server from the keychain. If it was the active
  server, its queued offline mutations are discarded too. Non-sensitive onboarding/tour
  progress flags are not server credentials and remain until **Delete All Data** or
  app-data clearing.
- **Clear cache:** Deletes all downloaded audio files and their database records —
  across every saved server (storage usage and eviction are global by design).
- **Delete all data:** Settings → Storage → "Delete All Data" wipes the local library
  database, queue, pending scrobbles, queued offline mutations, downloads, cover cache,
  saved servers (keychain), localStorage preferences, and onboarding/tour progress
  flags, then signs you out. This is
  the complete local wipe button. It wipes data for **all** saved servers, not only the
  active one.
- **Uninstall:** Removes the application. Android builds set `allowBackup="false"` so
  auto-backup does not include app data. On desktop OSes, keychain entries and files in
  the data/cache directories may require manual cleanup depending on the operating system.

## Security Safeguards

- Credentials are stored in the OS keychain, not in application-level storage.
- **Privacy defaults:** a fresh install starts with scrobbling off and
  Require HTTPS on. Neither is switched on by an update, a server response,
  or a first-run prompt.
- **Local database at rest:** rows removed by a deletion (including
  **Delete All Data**) are overwritten in the database file rather than left
  behind as free pages — every connection is opened with
  `PRAGMA secure_delete = ON`, and the wipe path VACUUMs afterwards. **Neither
  is a secure erase.** On flash storage (wear-levelling) and copy-on-write file
  systems the old blocks may remain recoverable, and anything you copied,
  backed up or synced outside the app's own data, cache and download
  directories is outside its reach: the wipe deletes what the app owns, not
  every trace of it on the machine. Database
  files are created owner-only (`0600`). The library database is stored in
  plaintext on disk, protected by OS file permissions rather than an
  encryption layer, and it never holds credentials.
- All SQL queries use parameterized statements.
- The Content Security Policy restricts script and style sources and limits
  `connect-src` to the app's own origin and Tauri IPC (so webview `fetch()`
  cannot reach arbitrary hosts); media and images load only through the app's
  own credential-free `stream://` and `cover://` protocols — Rust performs the
  authenticated upstream requests, including on cleartext LAN servers, and the
  webview never sends `fetch()` to the server.
- Cleartext HTTP logins require an explicit acknowledgement, and an active
  HTTP connection is marked by the persistent security indicator described in
  [Insecure (HTTP) Connections](#insecure-http-connections).
- Production builds disable browser devtools.
- The Rust codebase forbids unsafe code (`unsafe_code = "forbid"`).
- Rate limiting is applied to failed authentication attempts; the failure/lockout
  schedule is stored in the local SQLite database, so lockouts (30 s doubling to a
  15-minute cap) survive app restarts.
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
