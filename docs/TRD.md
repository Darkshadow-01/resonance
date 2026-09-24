# Technical Requirements Document (TRD)

## 1. System Overview

The application is a cross-platform client (Linux, iOS, Android) connecting to user-hosted Navidrome servers using the Subsonic/OpenSubsonic API protocol. It utilizes a local-first architecture, aggressively caching metadata and media to provide a seamless, offline-capable experience.

## 2. Client Architecture

We will use **Tauri v2** to deliver a single codebase across Desktop and Mobile.

- **Core Logic / Backend (Rust):** Handles networking, SQLite database management, filesystem interactions, native audio playback, and download management.
- **Frontend (SvelteKit + TypeScript):** Handles the UI, state management, and user interactions. Svelte 5 (with runes: `$state`, `$derived`, `$effect`) provides the high performance and minimal bundle size required for a fluid mobile experience.
- **Styling:** TailwindCSS + custom CSS for premium animations/glassmorphism.

### 2.1 SvelteKit Configuration (Mandatory for Tauri)

SvelteKit **must** be configured as a Single-Page Application (SPA) since Tauri does not support a live Node.js server for SSR at runtime.

**Required setup:**

- Install `@sveltejs/adapter-static`
- Configure `svelte.config.js`:
  ```javascript
  import adapter from '@sveltejs/adapter-static';
  import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';

  const config = {
    preprocess: vitePreprocess(),
    kit: {
      adapter: adapter({
        fallback: 'index.html', // Essential for SPA routing in Tauri
      }),
    },
  };
  export default config;
  ```
- Disable SSR in `src/routes/+layout.ts`:
  ```typescript
  export const ssr = false;
  export const prerender = true;
  ```
- Do **not** use `+page.server.ts`, `+layout.server.ts`, or `+server.ts` files — they will not function in a Tauri production build.

### 2.2 Tauri Build Configuration

`tauri.conf.json` must link to the SvelteKit static output:

```json
{
  "build": {
    "beforeDevCommand": "npm run dev",
    "beforeBuildCommand": "npm run build",
    "devUrl": "http://localhost:1420",
    "frontendDist": "../build"
  }
}
```

## 3. Backend/API Assumptions

- **Protocol:** Subsonic API (v1.16.1+ baseline compatibility) with OpenSubsonic extension support.
- **Format:** JSON responses strictly (`f=json` parameter on all requests).
- **Auth:** Token-based authentication (`u`, `t`, `s`, `v`, `c` parameters) for security, avoiding plaintext password transmission.
- **OpenSubsonic:** On first connection, call `getOpenSubsonicExtensions` to discover which extensions the server supports. Gracefully degrade if extensions are unavailable.

### 3.1 Subsonic API Endpoint Map

| Feature           | Endpoint(s)                                                                         | Notes                                                                               |
| :---------------- | :---------------------------------------------------------------------------------- | :---------------------------------------------------------------------------------- |
| Auth / Ping       | `ping`                                                                              | Verify connection & credentials                                                     |
| Fetch All Artists | `getArtists`                                                                        | Returns `ArtistID3[]` grouped by index                                              |
| Artist Detail     | `getArtist`, `getArtistInfo2`                                                       | Albums + bio/image — **`getArtistInfo2` not yet wired**; page uses local album data |
| Album Lists       | `getAlbumList2`                                                                     | Types: `newest`, `random`, `frequent`, `recent`, `starred`                          |
| Album Detail      | `getAlbum`                                                                          | Returns `AlbumID3` with `Child[]` (tracks)                                          |
| Track Detail      | `getSong`                                                                           | Returns single `Child` — **not yet wired**; no standalone track route               |
| Playlists         | `getPlaylists`, `getPlaylist`, `createPlaylist`, `updatePlaylist`, `deletePlaylist` | CRUD operations                                                                     |
| Search            | `search3`                                                                           | Returns artists, albums, songs                                                      |
| Stream Audio      | `stream`                                                                            | Params: `id`, `maxBitRate`, `format`                                                |
| Download Audio    | `download`                                                                          | Original quality file download                                                      |
| Cover Art         | `getCoverArt`                                                                       | Params: `id`, `size`                                                                |
| Favorites         | `star`, `unstar`, `getStarred2`                                                     | Star/unstar any entity                                                              |
| Scrobble          | `scrobble`                                                                          | Report playback to server                                                           |
| Scan Status       | `getScanStatus`                                                                     | Check if server is scanning                                                         |
| Lyrics            | `getLyricsBySongId`                                                                 | OpenSubsonic extension                                                              |
| Server Extensions | `getOpenSubsonicExtensions`                                                         | Discover supported OS extensions                                                    |

### 3.2 Subsonic JSON Response Envelope

All API responses are wrapped in a standard envelope that must be validated:

```json
{
  "subsonic-response": {
    "status": "ok",
    "version": "1.16.1",
    "type": "navidrome",
    "serverVersion": "0.53.3",
    "openSubsonic": true,
    ...entityData
  }
}
```

Error responses use `status: "failed"` with an `error` object containing `code` and `message` fields. The Zod schema must validate this envelope before accessing nested data.

## 4. Auth Model & Security

- **Credentials:** Username, Password, Server URL.
- **Token Generation:** `token = md5(password + salt)` where `salt` is a random string ≥6 characters. Since the Web Crypto API does **not** support MD5, token generation must use either:
  - A lightweight JS library (e.g., `spark-md5`, ~5KB gzipped), or
  - Delegation to a Rust Tauri command that performs the hash
- **Storage:** Tokens and server URL are stored using `tauri-plugin-secure-storage` (wraps native OS keychain: Keychain on iOS/macOS, Keystore on Android, Secret Service/GNOME Keyring on Linux). **Do NOT use `tauri-plugin-store`** — it stores data as plaintext JSON files and is not secure for credentials.
- **Password Handling:** The plaintext password is used only during token generation, then immediately discarded from memory. It is never persisted to disk.
- **Network:** Enforce HTTPS. Provide a clear warning (requiring manual override) if a user attempts to connect to an HTTP-only Navidrome instance.

## 5. Sync Strategy & Local-First Approach

- **Database:** Local SQLite database accessed via Rust (`rusqlite` with `bundled` feature flag for zero system dependencies). Single `Mutex<Connection>` — no connection pooling needed.
- **Database State Management:** The SQLite `Mutex<Connection>` is managed via `app.manage()` (Tauri State) and injected into commands as `State<'_, DbState>` — no global variables.
- **Subsonic API:** Returns typed Rust structs (`AlbumDetail`, `AlbumSong`, `Playlist`, etc.) — no raw `serde_json::Value` in sync engine. Star/unstar commands live in `star.rs` with testable inner functions taking `&Mutex<Connection>`.
- **Initial Sync:** On first login, a background Rust thread fetches the entire library structure (Artists, Albums, Tracks, Playlists) via paginated API calls and writes to SQLite.
- **Delta Sync:** Deferred to Phase 3. Will check `/rest/getScanStatus` and `/rest/getIndexes` to update modified records locally.
- **Frontend State:** Svelte subscribes to Rust-managed SQLite queries. The UI reads _only_ from the local DB, never directly from the network (except for initial streaming before cache completes).

## 6. Media Playback Architecture

### 6.1 Desktop (Linux)

- **Audio Engine:** HTML5 `<audio>` element managed by `PlayerStore` in the frontend. Rust `rodio` crate exists in Cargo.toml but is not the active playback path.
- **State Management:** `PlayerStore` (Svelte 5 runes) wraps `HTMLAudioElement` and delegates queue logic to `QueueManager`. Stream URLs built from auth state.
- **Playback Flow:** `PlayerStore.playTrack()` → `QueueManager.playTrack()` → `HTMLAudioElement.src = streamUrl` → `audio.play()`. Timeupdate/ended events drive state updates.
- **Gapless Playback:** Not yet implemented. HTML5 Audio does not support gapless. Research doc recommends Symphonia+cpal dual-buffer architecture (Phase 4).
- **Crossfade (Deferred):** Would use equal-power crossfade: `Gain_A = cos(t * π/2)`, `Gain_B = sin(t * π/2)` over configurable duration.

### 6.2 Mobile (iOS/Android) — DEFERRED to Phase 2

Mobile native audio requires Tauri mobile plugins (`tauri-plugin-native-audio`, `tauri-plugin-media-session`). Not yet implemented.

## 7. Search & Indexing

- **Execution:** Handled entirely by SQLite using Full-Text Search (FTS5) extensions.
- **Performance:** Indexed by Artist Name, Album Name, Track Title, and Year. Search results return in < 50ms.
- **Fallback:** If local FTS5 returns no results, optionally fall back to the Subsonic `search3` endpoint for server-side search.

## 8. Offline Caching Approach — IN PROGRESS (Phase 3)

- **Metadata:** Always cached in SQLite (implemented).
- **Images:** Album art fetched via `getCoverArt` API, served by browser cache (implemented).
- **Audio Files:** Phase 3 adds `track_downloads` table, `DownloadManager` in Rust, download commands, and offline playback. Downloads stored in `app_cache_dir()/downloads/`. Atomic writes via temp file + rename.
- **Storage Management:** Phase 3 adds cache size display, LRU eviction, and "Clear Cache" in Settings.

## 9. Observability & Error Handling

- **Logging:** Rust `tracing` crate writing to local rotating log files. Logs can be exported manually by the user via Settings for debugging.
- **Crash Reporting:** Optional integration (e.g., Sentry). Must be explicitly opted into during onboarding. If opted out, the app makes zero external network requests other than to the user's Navidrome server.
- **Error Types:** All Rust errors are mapped to a custom `AppError` enum that implements `Serialize`, allowing the TypeScript frontend to pattern-match on error types via discriminated unions.

## 10. Performance Constraints

- **Memory:** Max 150MB footprint on mobile during active playback.
- **Bundle Size:** Keep Tauri binary < 30MB.
- **Animation:** Minimum 60fps on mobile. Use CSS transforms (`transform`, `opacity`) avoiding layout-triggering properties.

## 11. Project File Structure

```
music_streaming/
├── docs/                           # Product & technical documentation
│   ├── PRD.md                      # Product requirements
│   ├── TRD.md                      # This document
│   ├── memory.md                   # Project memory (key decisions, constraints)
│   ├── implementation-plan.md      # Phase-by-phase build plan
│   ├── PHASE_1_SPEC.md             # Phase 1 implementation specification
│   ├── adr/                        # Architecture Decision Records
│   └── research-*.md               # Research docs (gapless, offline, scrobbling)
├── memory/                         # Durable decisions, architecture, API contracts
│   ├── decisions.md
│   ├── architecture.md
│   ├── api-contracts.md
│   └── constraints.md
├── src/                            # SvelteKit frontend (SPA mode)
│   ├── lib/
│   │   ├── types/
│   │   │   └── domain.ts           # Zod schemas (Subsonic response envelope)
│   │   ├── services/
│   │   │   ├── auth.ts             # Token generation, secure storage CRUD
│   │   │   ├── subsonic.ts         # buildSubsonicUrl, pingServer
│   │   │   ├── sync.ts             # triggerSync IPC call
│   │   │   ├── queries.ts          # 9 IPC wrappers (library, starred, search, playlists)
│   │   │   ├── star.ts             # Star/unstar IPC calls
│   │   │   ├── coverart.ts         # getCoverArtUrl(auth, coverArt, size) + handleImageError
│   │   │   └── types.ts            # TypeScript interfaces (TrackRow, AlbumRow, etc.)
│   │   ├── stores/
│   │   │   ├── auth.svelte.ts      # AuthStore singleton with Svelte 5 runes
│   │   │   ├── player.svelte.ts    # PlayerStore — delegates queue to QueueManager
│   │   │   └── queue_manager.ts    # Pure QueueManager state machine (testable)
│   │   ├── utils/
│   │   │   └── format.ts           # formatDuration(seconds, style)
│   │   ├── components/
│   │   │   ├── Player/             # NowPlaying, FullPlayer, QueuePanel
│   │   │   ├── Library/            # AlbumCard, ArtistRow, TrackRow
│   │   │   └── Common/             # StarButton, Sidebar
│   │   └── __tests__/              # Service tests (auth, subsonic, coverart)
│   ├── routes/
│   │   ├── +layout.ts             # ssr = false, prerender = true
│   │   ├── +layout.svelte         # Global layout (sidebar, auth guard, keyboard shortcuts)
│   │   ├── +page.svelte           # Home (Discover/Albums/Artists/Starred tabs)
│   │   ├── login/+page.svelte
│   │   ├── search/+page.svelte
│   │   ├── playlists/+page.svelte
│   │   ├── playlist/[id]/+page.svelte
│   │   ├── album/[id]/+page.svelte
│   │   ├── artist/[id]/+page.svelte
│   │   └── settings/+page.svelte
│   ├── app.css                     # TailwindCSS v4, dark theme, scrollbar, range inputs
│   └── app.html                    # HTML shell
├── src-tauri/
│   ├── src/
│   │   ├── main.rs                 # Tauri entry point
│   │   ├── lib.rs                  # Module declarations + 43 IPC command registration
│   │   ├── db.rs                   # SQLite schema (5 tables, 3 FTS5), Mutex<Connection>
│   │   ├── error.rs                # AppError enum (Serialize, Display, From impls)
│   │   ├── subsonic_client.rs      # SubsonicApi trait + SubsonicClient impl + typed structs
│   │   ├── sync_engine.rs          # SyncEngine<'a, C: SubsonicApi> with typed responses
│   │   ├── queries.rs              # 9 query commands + row mappers (8 tests)
│   │   ├── sync.rs                 # start_sync Tauri command (thin wrapper)
│   │   ├── star.rs                 # star_entity + star_entity_cmd (5 tests)
│   │   ├── audio_engine.rs         # AudioEngine (rodio wrapper, not active path)
│   │   └── audio_commands.rs       # 7 Tauri IPC commands for audio
│   ├── Cargo.toml                  # tauri 2, rusqlite (bundled), reqwest, rodio, tokio
│   ├── capabilities/               # Tauri v2 capability files
│   ├── tauri.conf.json             # Tauri config (devUrl: localhost:1420)
│   └── build.rs                    # tauri_build::build()
├── opencode.json                   # OpenCode config (ponytail plugin)
├── .opencode/skills/               # UI/UX Pro Max skill
├── svelte.config.js                # adapter-static, SPA fallback
├── tsconfig.json                   # strict: true, noUncheckedIndexedAccess: true
├── vite.config.js                  # Port 1420, vitest config
└── package.json                    # Svelte 5, TailwindCSS v4, vitest
```
