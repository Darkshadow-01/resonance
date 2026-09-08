# Product Requirements Document (PRD)

## 0. Product Identity

- **Working Name:** Resonance
- **Client Identifier:** `resonance` (used as the `c` parameter in all Subsonic API requests)
- **Tagline:** Premium, local-first music for your self-hosted library.
- **Description:** A cross-platform Navidrome client that brings flagship commercial app quality to the self-hosted music ecosystem.

## 1. Product Vision

To build the most beautifully crafted, high-performance, and privacy-respecting music client for self-hosted libraries. We are bringing the premium, fluid experience of top-tier commercial streaming apps (Spotify, Apple Music) to the self-hosted ecosystem, starting with a world-class Navidrome client.

## 2. Problem Statement

Self-hosted music enthusiasts have solved the problem of data ownership using servers like Navidrome. However, the client-side experience remains fragmented, utilitarian, and visually dated. Users are forced to choose between beautiful commercial apps that spy on them and rent their music, or open-source apps that respect their privacy but feel clunky, slow, and lack modern UX polish.

## 3. Target Users / Personas

- **The Privacy Advocate:** Wants complete control over their data. Dislikes telemetry, ad-tech, and subscription lock-in.
- **The Audiophile:** Maintains a meticulously curated FLAC/ALAC library. Demands lossless, gapless playback without unwanted compression or downsampling.
- **The Self-Host Pro:** Runs a homelab (Unraid, Proxmox, Raspberry Pi). Uses Navidrome. Wants a client that "just works" flawlessly across their Linux desktop, Android phone, and iPad.

## 4. Core Value Proposition

A premium, local-first music client that treats your self-hosted Navidrome library with the respect of a flagship commercial product. Lightning fast, offline-capable, tracker-free, and stunningly designed.

## 5. Scope for MVP (Phase 1)

- **Platform Support:** Linux desktop (primary). iOS and Android deferred to Phase 2 (Tauri mobile native audio requires platform-specific plugins). macOS and Windows deferred to Phase 2.
- **Auth:** Direct Subsonic API authentication (Server URL, Username, Password). No email or third-party accounts required. Token-based auth using `md5(password + salt)` — plaintext password is never stored after token generation.
- **Playback:** Lossless playback of FLAC, ALAC, MP3, AAC, and OGG via HTML5 Audio streaming. Gapless playback deferred to Phase 4 (requires Symphonia+cpal dual-buffer architecture).
- **Library Management:** Albums, Artists, Tracks, Navidrome-synced Playlists, and Starred/Favorites.
- **Local-First Architecture:** Rapid metadata caching via local SQLite. Instant search and offline browsing.
- **Offline Mode:** Manual track/album/playlist downloading for offline listening.
- **UI/UX:** Dark-mode optimized (dark mode only for MVP), premium fluid interface, responsive layouts for desktop and mobile.

## 6. Non-Goals (For Phase 1)

- Building a custom backend server (we rely entirely on the user's Navidrome server via Subsonic API).
- Algorithmic radio or AI-generated playlists (rely on user curation).
- Social sharing features (no "share to Instagram story" in MVP).
- Podcasts or video support.
- Complex multi-server unified search (one active server at a time for MVP).
- Light mode / theme switching (dark mode only for MVP).
- macOS or Windows builds (deferred to Phase 2).
- iOS or Android builds (deferred to Phase 2 — requires Tauri mobile native audio plugins).
- Gapless playback (deferred to Phase 4 — requires Symphonia+cpal dual-buffer architecture).
- Offline downloads (deferred to Phase 3 — requires DownloadManager and local file caching).
- System media controls / lock screen integration (deferred to Phase 2).
- Scrobbling (deferred to P2).
- Lyrics (deferred to P2).
- ReplayGain / volume normalization (deferred to P2).
- Crossfade (deferred to P2).
- Background playback on mobile (deferred to Phase 2).
- Delta sync (deferred to Phase 3 — requires getScanStatus + getIndexes endpoints).

## 7. Success Metrics

- **Performance:** App startup to interactive state < 2.0 seconds. Search results latency < 50ms (local FTS5). Navigation transitions < 100ms.
- **Reliability:** Crash-free session rate > 99.5%.
- **Playback:** Audio streams successfully from Navidrome. Play/pause/seek/next/prev all functional.
- **Test Coverage:** 86 tests passing (68 TypeScript, 18 Rust). Zero type errors.

## 8. Feature Priorities

| Priority | Feature                           | Description                                                                                                                                                      |
| :------- | :-------------------------------- | :--------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **P0**   | Subsonic Auth                     | Securely connect to Navidrome via URL, Username, Password (token auth). Token generated as `md5(password + salt)`, transmitted as `t` and `s` params.            |
| **P0**   | Core Playback                     | HTML5 Audio streaming with play/pause/skip/seek. Lossless streaming from Navidrome. Gapless deferred to Phase 4.                                                 |
| **P0**   | Local Metadata Sync               | Pull down Navidrome library metadata into a local SQLite database for instant UI. Uses `getArtists`, `getAlbumList2`, `getAlbum` endpoints.                      |
| **P1**   | Starred / Favorites               | Star/unstar tracks, albums, and artists. Synced via `star`, `unstar`, `getStarred2` Subsonic endpoints. Optimistic UI updates.                                   |
| **P1**   | Offline Downloads                 | Deferred to Phase 3. Requires DownloadManager and local file caching.                                                                                            |
| **P1**   | Global Search                     | Instant fuzzy search across local SQLite FTS5 metadata cache. Debounced 150ms. Results grouped by type.                                                          |
| **P1**   | Queue Management                  | Up Next, Reorder, Clear, Repeat (off/all/one), Shuffle (Fisher-Yates). Pure state machine, testable without DOM.                                                 |
| **P2**   | Scrobbling                        | Call the Subsonic `scrobble` endpoint to report plays. Navidrome handles Last.fm/ListenBrainz scrobbling server-side — no direct Last.fm API integration needed. |
| **P2**   | ReplayGain / Volume Normalization | Honor `replayGain` data from track metadata (provided by OpenSubsonic `Child` response). Apply track/album gain normalization.                                   |
| **P2**   | Media Keys & CarPlay              | OS-level media controls, lock screen integration, basic Android Auto/CarPlay.                                                                                    |
| **P2**   | Lyrics                            | Display synced/unsynced lyrics via OpenSubsonic `getLyricsBySongId` endpoint.                                                                                    |

## 9. UX Principles

- **Speed over Spinners:** Data must be locally cached. The user should never see a loading spinner for text/metadata once the initial sync is done.
- **Invisible Complexity:** Hide the "server/self-hosted" nature of the app once logged in. It should feel like Spotify, not an IT dashboard.
- **Tactile & Fluid:** Emphasize micro-interactions, gesture-based navigation (swipe to go back, swipe to queue), and physical-feeling UI components.

## 10. Trust & Privacy Principles

- **Zero Third-Party Trackers:** No Google Analytics, no Facebook SDK, no Mixpanel.
- **Opt-In Only:** Any crash reporting (e.g., Sentry) is strictly opt-in and anonymized.
- **On-Device Processing:** All search and sorting happens locally on the user's hardware.

## 11. Risks & Assumptions

- **Risk:** Tauri v2 mobile support is relatively new; native audio handling might require writing custom Rust/Swift/Kotlin plugins.
- **Assumption:** The Subsonic API provided by Navidrome is stable and performant enough to handle initial full-library syncs without timing out.
- **Risk:** iOS background execution limits might restrict large background library syncs. _Mitigation: Perform delta syncs actively while the app is in the foreground._
- **Risk:** MD5 hashing is not available in Web Crypto API — token generation must use a lightweight JS library (`spark-md5`) or be delegated to the Rust backend.
- **Assumption:** Navidrome supports OpenSubsonic extensions (lyrics, replay gain, etc.). If the server doesn't support them, the app degrades gracefully by hiding those features.
