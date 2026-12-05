# Product Requirements Document (PRD)

> **Accuracy note (2026-10-05, ticket 41):** this document describes the original
> Phase-1 plan. Development continued well beyond the planned phases — offline
> downloads, scrobbling (opt-in), lyrics, ReplayGain, crossfade, delta sync,
> multi-server isolation, mobile workflows, MPRIS, ratings, and diagnostics have
> since shipped. Items below marked _deferred_ should be read against
> [`CHANGELOG.md`](../CHANGELOG.md), which is the authority on what is actually in
> the build. Test counts in §7 are periodically stale by design; run the suites
> (`npm run test`, `cargo test`) for exact numbers.

## 0. Product Identity

- **Working Name:** Resonance
- **Client Identifier:** `resonance` (used as the `c` parameter in all Subsonic API requests)
- **Tagline:** Premium, local-first music for your self-hosted library.
- **Description:** A cross-platform Navidrome client that brings top-tier player craft to the self-hosted music ecosystem.

## 1. Product Vision

To build the most beautifully crafted, high-performance, and privacy-respecting music client for self-hosted libraries. The quality bar is a **canon**, not a claim: we study the craft of top-tier commercial players — ADR-0007, ADR-0008 and `docs/design-references/` name them and are where they belong — and matching them is a direction rather than a current state. The motion and latency gaps are tracked in `DESIGN.md` §9, and performance is described as a number beside the eval baseline (`docs/eval.md`), never as an adjective; where a number is unmeasured, the docs say so. The first target is a world-class Navidrome client on the self-hosted ecosystem's own terms.

## 2. Problem Statement

Self-hosted music enthusiasts have solved the problem of data ownership using servers like Navidrome. However, the client-side experience remains fragmented, utilitarian, and visually dated. Users are forced to choose between beautiful commercial apps that spy on them and rent their music, or open-source apps that respect their privacy but feel clunky, slow, and lack modern UX polish.

## 3. Target Users / Personas

- **The Privacy Advocate:** Wants complete control over their data. Dislikes telemetry, ad-tech, and subscription lock-in.
- **The Audiophile:** Maintains a meticulously curated FLAC/ALAC library. Demands lossless, gapless playback without unwanted compression or downsampling.
- **The Self-Host Pro:** Runs a homelab (Unraid, Proxmox, Raspberry Pi). Uses Navidrome. Wants a client that "just works" flawlessly across their Linux desktop, Android phone, and iPad.

## 4. Core Value Proposition

A premium, local-first music client that treats your self-hosted Navidrome library with the respect of a flagship commercial product. Lightning fast, offline-capable, tracker-free, and stunningly designed.

## 5. Scope for MVP (Phase 1)

- **Platform Support:** Linux desktop (primary). iOS is deferred to Phase 2. Android is a development target, not a supported platform (see below). macOS and Windows deferred to Phase 2. **Android's status today — what is measured on a device and what is still missing — is [ADR-0009](adr/0009-android-support-status.md): a development target, not a supported platform.**
- **Auth:** Direct Subsonic API authentication (Server URL, Username, Password). No email or third-party accounts required. Token-based auth using `md5(password + salt)` — plaintext password is never stored after token generation.
- **Playback:** Lossless playback of FLAC, ALAC, MP3, AAC, and OGG. The desktop default is the native Rust engine (symphonia decode + cpal output), which also provides gapless seams and crossfade; the webview `<audio>` element remains a device-failure fallback, and mobile uses the native-audio plugin. AAC-in-MP4 gapless has the container-priming caveat documented in ADR-0005.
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
- macOS or Windows builds (deferred to Phase 2 — bundle targets exist; not regularly tested on this machine).
- iOS or Android builds (deferred to Phase 2 — **now have debug workflow builds** via `mobile.yml`; the Android engine has since been measured on a physical device, while Android logins still do not survive a restart and no asserted test covers on-device execution — see [ADR-0009](adr/0009-android-support-status.md)).
- ~~Gapless playback (deferred to Phase 4).~~ **Shipped in the native engine** (desktop default; AAC-in-MP4 has the ADR-0005 priming caveat). The HTML fallback is not gapless.
- ~~Offline downloads (deferred to Phase 3 — requires DownloadManager and local file caching).~~ **Shipped** (DownloadManager, resume, TTL, configurable cap).
- System media controls / lock screen integration (deferred to Phase 2). _Desktop **MPRIS** shipped; mobile lock-screen/background controls still not shipped._
- ~~Scrobbling (deferred to P2).~~ **Shipped** (opt-in, off by default).
- ~~Lyrics (deferred to P2).~~ **Shipped** (OpenSubsonic + legacy fallback).
- ~~ReplayGain / volume normalization (deferred to P2).~~ **Shipped** (capability-gated).
- ~~Crossfade (deferred to P2).~~ **Shipped** (desktop only).
- Background playback on mobile (deferred to Phase 2). _Still not shipped._
- ~~Delta sync (deferred to Phase 3 — requires getScanStatus + getIndexes endpoints).~~ **Shipped** (`run_delta_sync` is the default sync command).

## 7. Success Metrics

- **Performance:** App startup to interactive state < 2.0 seconds. Search results latency < 50ms (local FTS5). Navigation transitions < 100ms.
- **Reliability:** Crash-free session rate > 99.5%.
- **Playback:** Audio streams successfully from Navidrome. Play/pause/seek/next/prev all functional.
- **Test Coverage:** 1,726 TypeScript tests (115 files) and 680 Rust tests as measured on 2026-10-24; exact counts move with every change — run `npm run test` and `cargo test --all` — and the gates require zero type errors.

## 8. Feature Priorities

| Priority | Feature                           | Description                                                                                                                                                                                             |
| :------- | :-------------------------------- | :------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **P0**   | Subsonic Auth                     | Securely connect to Navidrome via URL, Username, Password (token auth). Token generated as `md5(password + salt)`, transmitted as `t` and `s` params.                                                   |
| **P0**   | Core Playback                     | Native Rust engine on desktop (HTML5 fallback), native plugin on mobile; play/pause/skip/seek, lossless streaming from Navidrome, gapless seams and crossfade.                                          |
| **P0**   | Local Metadata Sync               | Pull down Navidrome library metadata into a local SQLite database for instant UI. Uses `getArtists`, `getAlbumList2`, `getAlbum` endpoints.                                                             |
| **P1**   | Starred / Favorites               | Star/unstar tracks, albums, and artists. Synced via `star`, `unstar`, `getStarred2` Subsonic endpoints. Optimistic UI updates.                                                                          |
| **P1**   | Offline Downloads                 | ~~Deferred to Phase 3.~~ **Shipped**: DownloadManager and local file caching (resume, TTL, configurable cap).                                                                                           |
| **P1**   | Global Search                     | Instant search across local SQLite FTS5 metadata cache (multi-term **AND** with prefix matching, not fuzzy edit-distance). Debounced 150ms. Results grouped by type.                                    |
| **P1**   | Queue Management                  | Up Next, Reorder, Clear, Repeat (off/all/one), Shuffle (Fisher-Yates). Pure state machine, testable without DOM.                                                                                        |
| **P2**   | Scrobbling                        | **Shipped** (opt-in, off by default): calls the Subsonic `scrobble` endpoint to report plays. Navidrome handles Last.fm/ListenBrainz scrobbling server-side — no direct Last.fm API integration needed. |
| **P2**   | ReplayGain / Volume Normalization | **Shipped** (capability-gated): honors `replayGain` data from track metadata (provided by OpenSubsonic `Child` response). Apply track/album gain normalization.                                         |
| **P2**   | Media Keys & CarPlay              | **Desktop MPRIS shipped** (unit-tested; manual desktop verification pending). Lock screen, Android Auto/CarPlay **not** shipped.                                                                        |
| **P2**   | Lyrics                            | **Shipped**: display synced/unsynced lyrics via OpenSubsonic `getLyricsBySongId` endpoint with legacy `getLyrics` fallback.                                                                             |

## 9. UX Principles

- **Speed over Spinners:** Data must be locally cached. The user should never see a loading spinner for text/metadata once the initial sync is done.
- **Invisible Complexity:** Hide the "server/self-hosted" nature of the app once logged in. It should feel like Spotify, not an IT dashboard.
- **Tactile & Fluid:** Emphasize micro-interactions, gesture-based navigation (swipe to go back, swipe to queue), and physical-feeling UI components.

## 10. Trust & Privacy Principles

- **Zero Third-Party Trackers:** No Google Analytics, no Facebook SDK, no Mixpanel.
- **No Telemetry At All:** There is no crash reporting, analytics, or usage telemetry —
  third-party or self-hosted — so there is nothing to opt into or out of. The only
  network destinations are the user's own Navidrome server and, when the server
  supplies one, the third-party host of an artist image (fetched through the
  SSRF-hardened `cover://remote` proxy).
- **On-Device Processing:** All search and sorting happens locally on the user's hardware.

## 11. Risks & Assumptions

- **Risk:** Tauri v2 mobile support is relatively new; native audio handling might require writing custom Rust/Swift/Kotlin plugins.
- **Assumption:** The Subsonic API provided by Navidrome is stable and performant enough to handle initial full-library syncs without timing out.
- **Risk:** iOS background execution limits might restrict large background library syncs. _Mitigation: Perform delta syncs actively while the app is in the foreground._
- **Risk:** MD5 hashing is not available in Web Crypto API — token generation must use a lightweight JS library (`spark-md5`) or be delegated to the Rust backend. _Resolved: delegated to Rust (`derive_subsonic_token`); no JS MD5 library ships._
- **Assumption:** Navidrome supports OpenSubsonic extensions (lyrics, replay gain, etc.). If the server doesn't support them, the app degrades gracefully by hiding those features.
