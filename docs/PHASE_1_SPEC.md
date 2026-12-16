# Phase 1 Specification — Resonance

**Status:** Implemented (with gaps identified below)
**Date:** 2025-09-06
**Version:** 0.1.0

> **Accuracy note (2026-10-05, ticket 41):** counts and architecture lines in
> this spec (e.g. "43 IPC commands", "AudioEngine (rodio, not active path)")
> describe the build as of the spec date. Today there are 72 IPC commands (68 async, 4 sync), and
> the `AudioEngine`/`rodio` path was removed — playback runs through
> `AudioController` + the `stream://` protocol. See `CHANGELOG.md`.

---

## Product Goal

Resonance is a premium, local-first Navidrome client for Linux desktop. It syncs library metadata from a remote Subsonic server into a local SQLite database, provides instant browsing and search, and streams audio on demand. The experience should feel closer to Apple Music or Tidal than to typical open-source music players.

## Target Users

Self-hosted music enthusiasts running Navidrome (or compatible Subsonic server) on their homelab who want a fast, polished, privacy-respecting desktop client. They value local-first architecture, instant search, and queue management.

## Phase 1 Goals

1. Connect to a Navidrome server via Subsonic token auth
2. Sync full library metadata into local SQLite
3. Browse artists, albums, tracks, and playlists
4. Search across the library instantly via FTS5
5. Play audio streams with queue management
6. Star/unstar items with server sync
7. Display a discovery home view

## Phase 1 Non-Goals

- Gapless playback (deferred — requires Symphonia+cpal dual-buffer)
- Offline downloads (deferred — Phase 3)
- System media controls / lock screen (deferred — Phase 2)
- Mobile platforms (deferred — Phase 2)
- Scrobbling (deferred — P2)
- Lyrics (deferred — P2)
- ReplayGain (deferred — P2)
- Crossfade (deferred — P2)
- Light mode / theme switching
- Multi-server support
- Social sharing
- Analytics or telemetry
- Custom backend server

---

## Core User Journeys

### 1. First Launch

1. App opens → redirect to `/login`
2. User enters server URL, username, password
3. HTTP warning shown if not HTTPS
4. Token generated via MD5, credentials saved to secure storage
5. Ping validates connection
6. Redirect to home → auto-sync triggers

### 2. Library Browsing

1. Home page shows 4 tabs: Discover, Albums, Artists, Starred
2. Discover shows recently added + random albums + starred highlights
3. Albums tab shows all albums sorted by creation date
4. Artists tab shows all artists alphabetically
5. Starred tab shows starred albums, artists, tracks

### 3. Album/Artist Detail

1. Click album → album detail page with cover art, track list, play button, star button
2. Click artist → artist page with circular image, album count, albums grid, star button

### 4. Search

1. Navigate to `/search`
2. Type query → debounced FTS5 search (150ms)
3. Results grouped: Artists, Albums, Tracks
4. Click result → navigate to detail page

### 5. Playback

1. Click track (from album, playlist, search, or starred) → starts playing
2. Queue populated with context (album tracks, playlist tracks, etc.)
3. NowPlaying bar appears at bottom with cover art, controls, progress, volume
4. Click bar → FullPlayer overlay with large art, seek bar, shuffle/repeat/star controls
5. Queue panel accessible from FullPlayer

### 6. Star/Unstar

1. Click heart icon on any album, artist, or track
2. Optimistic UI update (immediate visual feedback)
3. Server call + local DB update
4. Revert on failure

### 7. Settings / Sign Out

1. Settings page shows server URL, username
2. Re-sync button (currently no handler)
3. Sign out clears credentials and redirects to login

---

## Functional Requirements

### FR-001: Subsonic Authentication

- **Behavior:** Login with server URL, username, password. Token auth via MD5.
- **User value:** Secure connection to self-hosted server.
- **Priority:** P0
- **Platform notes:** Secure storage via tauri-plugin-secure-storage. Password never persisted.
- **Acceptance criteria:**
  - Token generated correctly from password + salt
  - Credentials stored in OS keychain
  - Invalid credentials show clear error
  - HTTP connections show warning
  - Logout clears all stored credentials

### FR-002: Library Sync

- **Behavior:** Fetch all artists, albums, tracks, playlists from server into local SQLite.
- **User value:** Fast local browsing without network latency.
- **Priority:** P0
- **Platform notes:** Paginated album fetch (500/batch). Progress events emitted.
- **Acceptance criteria:**
  - All artists, albums, tracks synced
  - Playlists synced with track ordering
  - FTS5 triggers auto-update search index
  - Progress UI shows during sync
  - Sync completes without error for typical libraries

### FR-003: Library Browsing

- **Behavior:** Browse artists, albums, tracks, playlists from local DB.
- **User value:** Instant access to full library.
- **Priority:** P0
- **Platform notes:** All reads from SQLite, no network calls.
- **Acceptance criteria:**
  - Albums sorted by creation date (newest first)
  - Artists sorted alphabetically
  - Tracks sorted by track number within album
  - Playlists sorted alphabetically
  - Cover art displayed for albums/artists
  - Empty states for missing data

### FR-004: Search

- **Behavior:** Full-text search across artists, albums, tracks.
- **User value:** Find any item instantly.
- **Priority:** P1
- **Platform notes:** SQLite FTS5 with auto-sync triggers.
- **Acceptance criteria:**
  - Results grouped by type (artists, albums, tracks)
  - Debounced input (150ms)
  - Loading indicator during search
  - "No results" state
  - Click result navigates to detail

### FR-005: Playback

- **Behavior:** Stream audio from server, play/pause/skip/seek.
- **User value:** Listen to music.
- **Priority:** P0
- **Platform notes:** HTML5 Audio element. Stream URL built from auth state.
- **Acceptance criteria:**
  - Play/pause toggle works
  - Progress bar tracks position
  - Seek works (click and drag)
  - Next/prev track navigation
  - Volume control
  - Cover art in NowPlaying bar
  - Auto-advance to next track on completion

### FR-006: Queue Management

- **Behavior:** Manage playback queue with next/prev/shuffle/repeat.
- **User value:** Control playback order.
- **Priority:** P1
- **Platform notes:** Pure state machine (QueueManager). No DOM dependency.
- **Acceptance criteria:**
  - Shuffle with Fisher-Yates algorithm
  - Repeat modes: off, all, one
  - Remove from queue
  - Reorder queue (drag)
  - Current track highlighted
  - Queue panel in FullPlayer

### FR-007: Star/Unstar

- **Behavior:** Mark items as favorites, sync with server.
- **User value:** Curate personal favorites.
- **Priority:** P1
- **Platform notes:** Server + local DB update. Optimistic UI.
- **Acceptance criteria:**
  - Heart icon toggles on all entity types
  - Server call made
  - Local DB updated
  - Revert on failure
  - Starred items filterable

### FR-008: Playlists

- **Behavior:** View server playlists, play playlist tracks.
- **User value:** Access curated playlists.
- **Priority:** P1
- **Platform notes:** Playlists synced during library sync.
- **Acceptance criteria:**
  - Playlist list shows all playlists
  - Playlist detail shows tracks in order
  - Play button plays entire playlist
  - Track count and duration shown

### FR-009: Discovery Home

- **Behavior:** Home page shows recently added, random, starred items.
- **User value:** Discover music in library.
- **Priority:** P1
- **Platform notes:** Random albums shuffled on each load.
- **Acceptance criteria:**
  - Recently added section (first 12 albums by creation date)
  - "For You" section (12 random albums)
  - Starred albums highlight
  - Tab navigation between Discover/Albums/Artists/Starred

---

## Non-Functional Requirements

### NFR-001: Performance

- Navigation transitions < 100ms
- Search results < 50ms (local FTS5)
- App startup < 2s

### NFR-002: Reliability

- Crash-free session rate > 99.5%
- Graceful error handling for failed API calls
- Retry logic for transient failures

### NFR-003: Security

- Credentials stored in OS keychain
- No secrets in source, logs, or SQLite
- TLS preferred, HTTP warning shown
- Token auth only (password never persisted)

### NFR-004: Offline Behavior

- Library metadata available offline (local SQLite)
- Audio requires network (streaming)
- Search works offline

### NFR-005: Accessibility

- WCAG AA contrast ratios
- Keyboard navigation for all controls
- Aria labels on interactive elements
- Screen reader support

---

## Data Model

### Table: artists

| Field            | Type    | Notes                  |
| ---------------- | ------- | ---------------------- |
| id               | TEXT PK | Subsonic ID            |
| name             | TEXT    | Artist name            |
| album_count      | INTEGER | Number of albums       |
| cover_art        | TEXT    | Cover art ID           |
| artist_image_url | TEXT    | Artist photo URL       |
| starred          | TEXT    | Star timestamp or NULL |

### Table: albums

| Field      | Type    | Notes                  |
| ---------- | ------- | ---------------------- |
| id         | TEXT PK | Subsonic ID            |
| name       | TEXT    | Album name             |
| artist     | TEXT    | Artist name            |
| artist_id  | TEXT    | FK to artists          |
| song_count | INTEGER | Track count            |
| duration   | INTEGER | Total seconds          |
| created    | TEXT    | Creation timestamp     |
| cover_art  | TEXT    | Cover art ID           |
| year       | INTEGER | Release year           |
| genre      | TEXT    | Genre name             |
| starred    | TEXT    | Star timestamp or NULL |

### Table: tracks

| Field     | Type    | Notes                  |
| --------- | ------- | ---------------------- |
| id        | TEXT PK | Subsonic ID            |
| title     | TEXT    | Track title            |
| album     | TEXT    | Album name             |
| artist    | TEXT    | Artist name            |
| track     | INTEGER | Track number           |
| year      | INTEGER | Release year           |
| genre     | TEXT    | Genre name             |
| cover_art | TEXT    | Cover art ID           |
| size      | INTEGER | File size bytes        |
| duration  | INTEGER | Duration seconds       |
| bit_rate  | INTEGER | Bit rate               |
| path      | TEXT    | File path on server    |
| album_id  | TEXT    | FK to albums           |
| artist_id | TEXT    | FK to artists          |
| starred   | TEXT    | Star timestamp or NULL |

### Table: playlists

| Field      | Type    | Notes              |
| ---------- | ------- | ------------------ |
| id         | TEXT PK | Subsonic ID        |
| name       | TEXT    | Playlist name      |
| comment    | TEXT    | Description        |
| owner      | TEXT    | Owner username     |
| song_count | INTEGER | Track count        |
| duration   | INTEGER | Total seconds      |
| created    | TEXT    | Creation timestamp |
| cover_art  | TEXT    | Cover art ID       |

### Table: playlist_tracks

| Field       | Type    | Notes             |
| ----------- | ------- | ----------------- |
| playlist_id | TEXT    | FK to playlists   |
| track_id    | TEXT    | FK to tracks      |
| position    | INTEGER | Order in playlist |

### FTS5 Tables

- `artists_fts` — indexed on name
- `albums_fts` — indexed on name, artist
- `tracks_fts` — indexed on title, artist, album

---

## API Contract

### Subsonic Endpoints Used

| Endpoint        | Purpose               | Auth  | Caching          |
| --------------- | --------------------- | ----- | ---------------- |
| `ping`          | Verify connection     | Token | None             |
| `getArtists`    | Fetch all artists     | Token | Local SQLite     |
| `getAlbumList2` | Paginated albums      | Token | Local SQLite     |
| `getAlbum`      | Album detail + tracks | Token | Local SQLite     |
| `getPlaylists`  | List playlists        | Token | Local SQLite     |
| `getPlaylist`   | Playlist tracks       | Token | Local SQLite     |
| `star`          | Mark favorite         | Token | Local SQLite     |
| `unstar`        | Remove favorite       | Token | Local SQLite     |
| `stream`        | Audio stream          | Token | None (streaming) |
| `getCoverArt`   | Album/artist art      | Token | Browser cache    |

---

## Architecture

### Frontend (SvelteKit SPA)

- Routes: `/`, `/login`, `/settings`, `/search`, `/playlists`, `/playlist/[id]`, `/album/[id]`, `/artist/[id]`
- Stores: `auth.svelte.ts`, `player.svelte.ts`, `queue_manager.ts`
- Services: `auth.ts`, `subsonic.ts`, `sync.ts`, `queries.ts`, `star.ts`, `playlists.ts`, `prefs.ts`, `coverart.ts` (no standalone `error.ts`; error mapping lives in Rust `subsonic_client.rs` + UI catch blocks)
- Components: Sidebar, NowPlaying, FullPlayer, QueuePanel, AlbumCard, ArtistRow, TrackRow, StarButton

### Backend (Rust/Tauri)

- 43 IPC commands registered
- SQLite via rusqlite (bundled)
- Subsonic API client with typed deserialization
- SyncEngine with progress callbacks
- AudioEngine (rodio, not active path)

### IPC Boundary

- Frontend invokes via `invoke()` from @tauri-apps/api
- All commands return `AppResult<T>` (tagged union)
- Commands take `State<'_, DbState>` for DB access

---

## UI Principles

- Dark theme only (#000000 background)
- Album art provides color accent
- Sidebar navigation (desktop)
- NowPlaying bar at bottom (persistent)
- FullPlayer as overlay from NowPlaying bar
- Loading states: spinners
- Error states: red banners
- Empty states: centered icons + text
- Keyboard shortcuts: Space (play/pause), Arrows (seek/volume), M (mute), F (full player), Escape (close)

---

## Gaps (Current Implementation vs Spec)

| Gap                      | Priority | Effort  |
| ------------------------ | -------- | ------- |
| No delta sync            | Medium   | Phase 3 |
| No offline mode          | High     | Phase 3 |
| No system media controls | Medium   | Phase 2 |
| No gapless playback      | High     | Phase 4 |

**Resolved gaps (TICKET-001):**

- Settings re-sync button handler
- `.agents/AGENTS.md` created
- AudioEngine rodio code documented

---

## Explicit Deferred Work

1. **Gapless playback** — Requires Symphonia+cpal dual-buffer architecture. Research complete.
2. **Offline downloads** — Requires DownloadManager, local file caching. Research complete.
3. **Delta sync** — Requires getScanStatus + getIndexes endpoints.
4. **System media controls** — Requires tauri-plugin-media-session.
5. **Scrobbling** — Requires scrobble endpoint integration.
6. **Lyrics** — Requires OpenSubsonic getLyricsBySongId.
7. **ReplayGain** — Requires track/album gain from API.
8. **Mobile support** — Requires Tauri mobile plugins for native audio.
9. **Crossfade** — Requires dual-buffer audio mixing.
10. **Background playback** — Requires OS-level audio session management.
