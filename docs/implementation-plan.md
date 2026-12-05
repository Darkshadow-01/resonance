# Implementation Plan

## Phase 0: Foundation (COMPLETE)

**Goal:** Project scaffolding, tooling, and developer environment.

- **Completed:**
  - Tauri v2 project with SvelteKit (Svelte 5) and TypeScript
  - `@sveltejs/adapter-static` with `fallback: 'index.html'` and `ssr = false`
  - `tsconfig.json` with `strict: true` and `noUncheckedIndexedAccess: true`
  - SQLite schema (artists, albums, tracks, playlists, playlist_tracks) with FTS5
  - `rusqlite` with `bundled` feature (single Mutex<Connection>, no connection pooling)
  - `AppError` enum in `src-tauri/src/error.rs` implementing `Serialize`
  - `tauri-plugin-secure-storage` for credential management
  - TypeScript interfaces in `src/lib/services/types.ts`; Subsonic envelopes are deserialized by Rust serde types
  - TailwindCSS v4 with dark theme
  - Lucide icons (`@lucide/svelte`)
  - Vitest + svelte-check for testing

## Phase 1: Auth + Data Sync (COMPLETE)

**Goal:** Users can log in and sync their library.

- **Completed:**
  - Login UI with server URL, username, password
  - Token generation via `spark-md5` (MD5(password + salt)) _(since replaced by Rust-side `derive_subsonic_token`; `spark-md5` removed — see CHANGELOG)_
  - Secure credential storage via tauri-plugin-secure-storage
  - Ping validation with error handling
  - HTTP warning for non-HTTPS connections
  - Library sync (artists, albums, tracks, playlists)
  - Paginated album fetch (500/batch)
  - Progress events via Tauri emit
  - FTS5 auto-sync triggers
  - SyncEngine with MockApi tests

## Phase 2: Library + Playback (COMPLETE)

**Goal:** Browse library and play music.

- **Completed:**
  - Home page with Discover/Albums/Artists/Starred tabs
  - Album detail page with track list, play button, star button
  - Artist detail page with circular image, albums grid, star button
  - Playlist list and detail pages
  - Search with FTS5 and debounced input (150ms)
  - Star/unstar with optimistic UI + server sync
  - Playback with QueueManager (initially HTML5 `<audio>`; since replaced on desktop by the native Rust engine, with HTML kept as the device-failure fallback — ADR-0005)
  - NowPlaying bar with cover art, controls, progress, volume
  - FullPlayer overlay with seek bar, shuffle/repeat/star
  - Queue panel with track list and remove
  - Keyboard shortcuts (Space, Shift+arrows, Up/Down, M, Ctrl/Cmd+K, g then l, g then q, ? — there is no `F` binding)
  - Settings page with server info and sign out
  - 68 TypeScript tests + 18 Rust tests (counts at Phase 2 completion)

## Phase 3: Offline + Delta Sync (COMPLETE)

**Goal:** Complete the local-first promise with offline capabilities.

- **Completed:**
  - Download Manager (Rust): concurrent downloads via `download` endpoint, atomic writes, crash recovery
  - SQLite schema: `track_downloads`, `download_queue`, `sync_state` tables
  - Tauri commands: download, cancel, status, cache management (13 commands)
  - Frontend: download buttons on album/playlist pages, AlbumCard hover download, TrackRow indicators
  - Downloads page with active progress, downloaded tracks list, empty state
  - Settings: storage usage bar, track count, clear cache with confirmation
  - Delta sync: `getScanStatus` + `getIndexes` for incremental updates
  - Offline playback: player checks download status, plays from `file://` URL
  - LRU cache eviction with configurable 5GB max
  - 100 TypeScript tests + 44 Rust tests (counts at Phase 3 completion; current on 2026-10-24: 1,726 TypeScript tests across 115 files and 680 Rust tests — run the suites for exact numbers)
  - Design polish with impeccable/taste/ui-ux-pro-max skills

## Phase 3.5: Hardening Sprint + Architecture Deepening (COMPLETE)

**Goal:** Security hardening, tooling, and architectural improvements.

- **Completed:**
  - 5 security fixes: crypto.getRandomValues, sanitized errors, URL-encoded auth, mutex safety, reqwest timeouts
  - ESLint + Prettier configured and applied (0 errors)
  - GitHub Actions CI: frontend (lint/check/test/build) + backend (test/clippy/fmt)
  - Tauri hardening: devtools disabled, CSP tightened
  - Rust lints: unwrap_used/expect_used/panic = warn
  - Release profile: strip + lto + opt-level = "s"
  - Tracing + tracing-subscriber with env-filter
  - LICENSE (MIT), SECURITY.md, CONTRIBUTING.md
  - PlaybackRouter deepened with DI + 6 tests
  - SubsonicClient deserialization tests (8 tests)
  - Shared test helpers (SyncMockApi, StarMockApi)
  - sync.ts inverted dependency fixed (returns result, no UI coupling)
  - Root sync.rs folded into commands/sync.rs

- **Dependencies:** Phase 2 (complete)
- **Risks:** Large library download times. Cache size management.
- **Status:** Complete — hardening and architecture work landed; PHASE_3_SPEC.md remains the spec of record.

## Phase 4: Polish + Gapless + Premium (MOSTLY SHIPPED)

**Goal:** Elevate from functional to premium.

- **Planned:**
  - ~~True Gapless Playback via Symphonia+cpal~~ **Shipped in the native Rust engine** (desktop default; AAC-in-MP4 carries the ADR-0005 priming caveat; the HTML fallback is not gapless)
  - OS Media Session integration (lock screen, media keys) — **partially shipped**: desktop **MPRIS** + web Media Session API are wired (desktop unit-tested; mobile lock screen unverified on device)
  - ~~Scrobbling via Subsonic `scrobble` endpoint~~ **Shipped** (opt-in, off by default)
  - ~~Time-synced Lyrics via OpenSubsonic `getLyricsBySongId`~~ **Shipped** (legacy `getLyrics` fallback)
  - ~~ReplayGain volume normalization~~ **Shipped** (capability-gated)
  - ~~Crossfade with equal-power curve~~ **Shipped** (native engine; HTML fallback where transitions are handled)
  - Dynamic ambient backgrounds from album art colors — **shipped in the full player** (`ambient_color.ts`)
  - Smooth image loading (blur-up/fade-in) _(fade-in only; blur-up still open)_
  - Smart audio transitions (fade on seek) _(still open)_

- **Dependencies:** Phase 3
- **Risks:** Gapless timing precision. Mobile haptics feeling web-like.

## Phase 5: Beta + Release (DEFERRED)

**Goal:** Prepare for public release.

- **Planned:**
  - End-to-end testing across platforms (Playwright suite exists; Android/iOS device coverage is not a support claim — ADR-0009)
  - Store provisioning (Flathub, App Store, Play Store)
  - CI/CD pipeline (three workflows are defined: CI, Mobile CI, Release Integrity; **no remote is configured, so none has run on GitHub**)
  - App icon and marketing assets

- **Dependencies:** Phase 4
- **Risks:** App Store review rejection for "custom server" nature.
