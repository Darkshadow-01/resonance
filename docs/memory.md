# Project Memory (Graphify / Obsidian-style)

## Architecture & Decisions

- **Android support status**: **A development target, not a supported platform** — Linux desktop is the only supported platform ([ADR-0009](adr/0009-android-support-status.md)).
- **Phase 1 Goal**: Premium, local-first Subsonic (Navidrome) client for Desktop. Mobile was originally deferred to Phase 2 to derisk Tauri native audio first; Android/iOS debug builds now exist (`mobile.yml`). Since then the Rust engine has been measured playing a real track on a physical Android device (ticket 59), while Android logins still do not survive a restart (ticket 49), background playback does not exist, and no asserted test covers on-device execution — hence ADR-0009, which names the four criteria before any support claim.
- **Frontend Stack**: Tauri v2, Svelte 5 (Runes), TypeScript, TailwindCSS v4. No heavy component frameworks.
- **Backend Stack**: Rust, rusqlite (bundled feature) for SQLite.
- **State Management**: SQLite is the single source of truth for library metadata. Svelte reads via IPC. Network calls only fetch raw streams or delta sync data to DB.
- **Auth Model**: Subsonic token auth — `token = md5(password + salt)` computed **in Rust** (`derive_subsonic_token`; the frontend never bundles an MD5 library — `spark-md5` was removed) with a **16-character** random salt. Passwords are never persisted after token generation. `tauri-plugin-secure-storage` used.
- **Plugin Adoption (Graphify)**: Graphify installed via python virtual environment (`graphifyy`). Currently acting as the durable memory layer for the AI assistant context.
- **Plugin Adoption (Ponytail)**: YAGNI-first code enforcement. ~54% avg LOC reduction. Installed via opencode.json plugin config.
- **Plugin Adoption (UI/UX Pro Max)**: Design system generation with 192 industry-specific reasoning rules. Installed via uipro CLI.
- **Plugin Adoption (RTK)**: Shell output compression for token savings (60-90%). Installed via install.sh script.
- **Plugin Adoption (Impeccable)**: Design language for AI agents. 23 commands for frontend design polish. Installed via SKILL.md.
- **Plugin Adoption (Taste)**: Anti-slop frontend skill. Brief inference, design-system map, three dials (VARIANCE/MOTION/DENSITY). Installed via SKILL.md.

## Active Specs

- **Phase 1 (Complete)**: Desktop MVP built. 5 vertical slices completed: Foundation, Auth, Data Sync, Library UI, and Playback logic. Core architecture (Rust SQLite backend + Svelte SPA frontend) validated.
- **Phase 2 (Complete)**: Feature completeness for desktop spanning 12 vertical slices.
  - [x] Ticket 1: Security & Config Hardening
  - [x] Ticket 2: Artist Detail Page
  - [x] Ticket 3: Sync Progress UI
  - [x] Ticket 4: Error Discrimination
  - [x] Ticket 5: Global Search (FTS5)
  - [x] Ticket 6: Starred / Favorites
  - [x] Ticket 7: Queue Management
  - [x] Ticket 8: Home / Discovery View
  - [x] Ticket 9: Settings Page
  - [x] Ticket 10: Playlists
  - [x] Ticket 11: UI Polish Pass
  - [x] Ticket 12: Test Coverage & CI Gate
- **Phase 3 (Complete)**: Offline downloads + delta sync. 10 vertical slices completed.
  - [x] Ticket 13: Download Manager (Rust)
  - [x] Ticket 14: Download Commands
  - [x] Ticket 15: Frontend Download Store
  - [x] Ticket 16: Download UI (buttons, indicators)
  - [x] Ticket 17: Downloads Page
  - [x] Ticket 18: Settings Storage UI
  - [x] Ticket 19: Delta Sync
  - [x] Ticket 20: Offline Playback
  - [x] Ticket 21: Cache Management (LRU)
  - [x] Ticket 22: Tests + Polish
- **Phase 4 (mostly shipped)**: Gapless playback **shipped in the native Rust engine** (desktop default; AAC-in-MP4 carries the ADR-0005 priming caveat; HTML fallback is not gapless); ~~scrobbling, lyrics, ReplayGain~~ **shipped** (opt-in scrobble, OpenSubsonic + legacy lyrics, capability-gated ReplayGain); system media controls **shipped on desktop (MPRIS, unit-tested — live session unverified)**, mobile lock screen still open.
- **Phase 5 (Deferred)**: Beta hardening, store provisioning.

## Key Decisions

- Ensure FTS5 is used for search within rusqlite.
- Stick to single `Mutex<Connection>` for SQLite.
- **Audio playback** through the `AudioController` interface. Desktop default is `RustAudioController`, which drives the native engine (`src-tauri/src/audio/`: symphonia decode, cpal output, gapless/crossfade/EQ/ReplayGain) over Tauri IPC. `HtmlAudioController` is the device-failure fallback and plays the credential-free `stream://` URL; `NativeAudioController` uses the native-audio plugin on mobile. The old `rodio` wrapper is gone.
- **Cover art** centralized via `getCoverArtUrl(auth, coverArt, size)` in `src/lib/services/coverart.ts` — takes auth as parameter, not global import.
- **Player store** uses `QueuedTrack[]` directly (no lossy `TrackRow` conversion). `QueuedTrack` carries `cover_art` and `starred` for UI rendering.
- **Shuffle** uses Fisher-Yates algorithm, preserves current track at queue start.
- **Repeat** has 3 modes: off, all, one.
- **Star/Unstar** lives in `star.rs` with its own Tauri command. Inner function takes `&Mutex<Connection>` for testability.
- **Subsonic API** returns typed structs (`AlbumDetail`, `Playlist`, `AlbumSong`) — no raw `serde_json::Value` in sync engine.
- **Playlists** fetched from local DB (populated during sync via `getPlaylists`/`getPlaylist` Subsonic endpoints).
- **Sidebar navigation** for desktop (left sidebar, not bottom tabs).
- **Lucide icons** (`@lucide/svelte`) used throughout — Svelte 5 compatible, ISC license.
- **FullPlayer** opens as overlay from NowPlaying bar, includes queue panel and blurred album art background.
- **Download atomicity**: Downloads use `.download` temp extension + rename to prevent corruption.
- **LRU cache**: Default 5 GB max, enforced after each download and trimmed to 90% of the cap. Size cap, retention TTL, and downloads folder are configurable in Settings → Storage.
- **Delta sync**: Uses `getScanStatus` + `getIndexes` with `ifModifiedSince` timestamp stored in `sync_state` table.
- **Offline playback**: Player checks download status before streaming. Downloads play from `file://` URL.

## Known Constraints

- Subsonic API has no webhooks; we must rely on polling/delta-syncs.
- Android remains a development target, not a supported platform (ADR-0009): foreground playback has been measured on a device, but logins do not survive restart, background playback does not exist, and no asserted test covers on-device execution.
- SvelteKit must be configured with `adapter-static` (`ssr = false`, `fallback = 'index.html`).
- The HTML `<audio>` fallback cannot do gapless playback; the native Rust engine (symphonia + cpal) provides the gapless seam and crossfade on desktop.
- System media controls: **shipped on Linux desktop via MPRIS** (`mpris.rs`, unit-tested; live GNOME/KDE session manually unverified); mobile lock screen/background controls still open.
- Downloads default to `app_cache_dir()/downloads/`, but the folder is configurable in Settings → Storage. LRU eviction and retention manage disk usage.
