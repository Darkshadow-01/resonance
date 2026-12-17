# Technical Requirements Document (TRD)

> **Accuracy note (2026-10-05, ticket 41):** this document was written during
> design; where it says _deferred / not yet implemented / in progress_, the code
> has since moved on. Shipped since writing: delta sync, offline downloads with
> TTL/cap, crossfade, MPRIS, mobile native-audio plugin + debug builds, lyrics,
> ratings, diagnostics export, Rust-side token derivation, the `stream://`
> protocol. [`CHANGELOG.md`](../CHANGELOG.md) and the source are authoritative;
> §11's tree is a simplified snapshot, not a literal listing.

## 1. System Overview

The application is a cross-platform client (Linux, iOS, Android) connecting to user-hosted Navidrome servers using the Subsonic/OpenSubsonic API protocol. It utilizes a local-first architecture, aggressively caching metadata and media to provide a seamless, offline-capable experience.

## 2. Client Architecture

We will use **Tauri v2** to deliver a single codebase across Desktop and Mobile.

- **Core Logic / Backend (Rust):** Handles networking, SQLite database management, filesystem interactions, native audio playback, and download management.
- **Frontend (SvelteKit + TypeScript):** Handles the UI, state management, and user interactions. Svelte 5 (with runes: `$state`, `$derived`, `$effect`) provides the high performance and minimal bundle size required for a fluid mobile experience.
- **Styling:** TailwindCSS + custom CSS driven by the token system in `src/design-tokens.css`; `DESIGN.md` §2 + §7 bound blur to an overlay allow-list (ADR-0008) — never the content plane.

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

Error responses use `status: "failed"` with an `error` object containing `code` and `message` fields. The Rust response types must deserialize this envelope before nested data is accessed.

## 4. Auth Model & Security

- **Credentials:** Username, Password, Server URL.
- **Token Generation:** `token = md5(password + salt)` where `salt` is a **random 16-character** string. The Web Crypto API does **not** support MD5, so the hash is delegated to a Rust Tauri command (`derive_subsonic_token`); the frontend never bundles an MD5 library (`spark-md5` was removed) and keeps only the password + salt in memory during login.
- **Storage:** Desktop & web-shim store tokens and server URLs using `tauri-plugin-secure-storage`; on Android, `src/lib/services/authVault.ts` routes secret storage through the in-repo `tauri-plugin-android-vault` (`AndroidKeyStore` AES-256-GCM encryption + fail-closed error handling) rather than falling back to ephemeral memory. **Do NOT use `tauri-plugin-store`** — it stores data as plaintext JSON files and is not secure for credentials.
- **Password Handling:** The plaintext password is used only during token generation, then immediately discarded from memory. It is never persisted to disk.
- **Network:** Enforce HTTPS. Provide a clear warning (requiring manual override) if a user attempts to connect to an HTTP-only Navidrome instance.

## 5. Sync Strategy & Local-First Approach

- **Database:** Local SQLite database accessed via Rust (`rusqlite` with `bundled` feature flag for zero system dependencies). Single `Mutex<Connection>` — no connection pooling needed.
- **Database State Management:** The SQLite `Mutex<Connection>` is managed via `app.manage()` (Tauri State) and injected into commands as `State<'_, DbState>` — no global variables.
- **Subsonic API:** Returns typed Rust structs (`AlbumDetail`, `AlbumSong`, `Playlist`, etc.) — no raw `serde_json::Value` in sync engine. Star/unstar commands live in `star.rs` with testable inner functions taking `&Mutex<Connection>`.
- **Initial Sync:** On first login, a background Rust thread fetches the entire library structure (Artists, Albums, Tracks, Playlists) via paginated API calls and writes to SQLite.
- **Delta Sync:** **Shipped** — `run_delta_sync` is the default sync command; it checks `/rest/getScanStatus` and `/rest/getIndexes` to update modified records locally.
- **Frontend State:** Svelte subscribes to Rust-managed SQLite queries. The UI reads _only_ from the local DB, never directly from the network (except for initial streaming before cache completes).

## 6. Media Playback Architecture

### 6.1 Desktop (Linux / Windows / macOS)

- **Audio Engine:** `RustAudioController` is the desktop default. It drives the Rust engine (`src-tauri/src/audio/` and `resonance-core`) over Tauri IPC: symphonia + `opus-decoder` decode, cpal opens the output device, and the engine owns gapless seams, equal-power crossfade, 10-band EQ + per-output-device profiles (`deviceEq.ts`), configurable jitter buffers (`Standard` 750 ms / `High Stability` 1500 ms with live ring/underrun telemetry), and ReplayGain. `HtmlAudioController` wraps the webview `<audio>` element and is selected only when the engine cannot open a device; it plays the credential-free `stream://` URL. The old `rodio` wrapper is gone.
- **State Management:** `PlayerStore` (Svelte 5 runes) wraps the `AudioController` and delegates queue logic to `QueueManager`. Stream URLs are credential-free `stream://localhost/<id>` URLs resolved by Rust at play time (never built in the webview).
- **Playback Flow:** `PlayerStore.playTrack()` → `QueueManager` → `AudioController.setSrc(streamUrl)` → `play()`. On the engine path, progress/state/track-change events drive state updates; on the HTML path, `timeupdate`/`ended` do.
- **Gapless Playback:** **Shipped in the native engine** — the engine joins queued tracks with a gapless seam, including the container-priming trim for AAC-in-MP4 (ADR-0005). The HTML fallback is not gapless. `RustAudioController.handlesTransitions` keeps the player from warming a second element.
- **Crossfade:** **Shipped on the engine** (and on the HTML fallback where transitions are handled) — equal-power curve `Gain_A = cos(t * π/2)`, `Gain_B = sin(t * π/2)`; honors `prefers-reduced-motion` (which becomes a gapless seam) and blocks retry spam after a failed fade.

### 6.2 Mobile (iOS/Android)

**Development target status ([ADR-0009](adr/0009-android-support-status.md)):** `src-tauri/media-session` implements the ADR-0006 `ResonanceMediaSessionService` (androidx.media3 foreground service, `RustEnginePlayer` command bridge, audio-focus ducking/becoming-noisy handling, and compact/expanded `ResonanceWidgetProvider` home widgets) alongside `src-tauri/android-vault` (`AndroidKeyStore` AES-256-GCM credentials). `NativeAudioController` / Web Media Session fallbacks remain active for fallback compatibility, and **all on-device verification criteria in ADR-0009 remain open** — physical-device APK passes are still required before Android can be claimed as a supported platform.

## 7. Search & Indexing

- **Execution:** Handled entirely by SQLite using Full-Text Search (FTS5) extensions.
- **Performance:** Indexed by Artist Name, Album Name, Track Title, and Year. **Target** < 50 ms for a local FTS5 query — not yet measured in a release build.
- **Fallback:** If local FTS5 returns no results, optionally fall back to the Subsonic `search3` endpoint for server-side search.

## 8. Offline Caching Approach — SHIPPED (was Phase 3)

- **Metadata:** Always cached in SQLite (implemented).
- **Images:** Album art fetched via `getCoverArt` API through the `cover://` protocol with an on-disk LRU cache capped at 100 MB (implemented).
- **Audio Files:** `track_downloads` table + `DownloadManager` in Rust: download commands, offline playback, atomic writes via temp file + rename, HTTP resume for partials, ≥2-way parallel album downloads, throttled progress events. Downloads default to `app_cache_dir()/downloads/`; the folder is configurable in Settings → Storage.
- **Storage Management:** Cache size display, LRU eviction, TTL retention sweep (default 30 days), configurable size cap (default 5 GB), and "Clear Cache" in Settings.

## 9. Observability & Error Handling

- **Logging:** Rust `tracing` crate with a `fmt` subscriber writing to **stdout** (level via `RUST_LOG`, default `warn`) — there are no rotating log files. The webview keeps a bounded, sanitized error log in memory; the user views and **exports it as JSON from the hidden `/diagnostics` page** (command palette → "Diagnostics"), which also shows process-local performance metrics. Nothing is uploaded — no `fetch`, no telemetry.
- **Crash Reporting:** None. No crash reporter or telemetry SDK is integrated
  (there is no Sentry or equivalent dependency, and none is planned as a default),
  so there is no onboarding opt-in to collect. The app makes zero external network
  requests other than to the user's Navidrome server; diagnostics stay on-device.
- **Error Types:** All Rust errors are mapped to a custom `AppError` enum that implements `Serialize`, allowing the TypeScript frontend to pattern-match on error types via discriminated unions.

## 10. Performance Constraints

- **Memory:** Target ≤ 150 MB footprint on mobile during active playback (not yet measured on a device).
- **Bundle Size:** Target Tauri binary < 30 MB (not yet measured for a release artifact).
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
│   │   ├── services/
│   │   │   ├── auth.ts             # Token generation (Rust `derive_subsonic_token`), secure storage CRUD
│   │   │   ├── subsonic.ts         # buildSubsonicUrl, pingServer
│   │   │   ├── sync.ts             # triggerSync / runDeltaSync IPC calls
│   │   │   ├── queries.ts          # IPC wrappers (library, starred, search, playlists)
│   │   │   ├── star.ts             # Star/unstar IPC calls (queued offline via outbox)
│   │   │   ├── rating.ts           # setRating IPC (0–5 stars)
│   │   │   ├── coverart.ts         # cover:// URLs, remote artist-image proxy, handleImageError
│   │   │   └── types.ts            # TypeScript interfaces (TrackRow, AlbumRow, etc.)
│   │   ├── stores/
│   │   │   ├── auth.svelte.ts      # AuthStore singleton with Svelte 5 runes
│   │   │   ├── capabilities.svelte.ts # OpenSubsonic capability probe (lyrics, ReplayGain, smart playlists)
│   │   │   ├── player.svelte.ts    # PlayerStore — delegates queue to QueueManager
│   │   │   ├── audio_controller.ts # AudioController interface + Rust/HTML/native impls
│   │   │   └── queue_manager.ts    # Pure QueueManager state machine (testable)
│   │   ├── utils/
│   │   │   └── format.ts           # formatDuration(seconds, style)
│   │   ├── components/
│   │   │   ├── Player/             # NowPlaying, FullPlayer, QueuePanel, SignalPathPopover
│   │   │   ├── Library/            # AlbumCard, ArtistRow, TrackRow, VirtualList
│   │   │   ├── Settings/           # SettingsRail, ServerSection, PlaybackSection, AppearanceSection, OutputSection, StorageSection, SecurityAboutSection
│   │   │   └── Common/             # StarButton, RatingStars, Sidebar, TopNav, BottomNav, CommandPalette
│   │   ├── navigation/             # Shared routes & active-state predicates (routes.ts)
│   │   ├── services/               # IPC clients, search, jukebox.ts (OutputTarget), formats, etc.
│   │   └── __tests__/              # Service/component tests
│   ├── routes/
│   │   ├── +layout.ts             # ssr = false, prerender = true
│   │   ├── +layout.svelte         # Global layout (sidebar, auth guard, keyboard shortcuts, global error handlers)
│   │   ├── +error.svelte           # Route-level error surface
│   │   ├── +page.svelte           # Home (Home/Albums/Artists/Favorites tabs + discovery shelves)
│   │   ├── login/+page.svelte
│   │   ├── search/+page.svelte
│   │   ├── genres/+page.svelte
│   │   ├── playlists/+page.svelte
│   │   ├── playlist/[id]/+page.svelte
│   │   ├── album/[id]/+page.svelte
│   │   ├── artist/[id]/+page.svelte
│   │   ├── track/[id]/+page.svelte
│   │   ├── now-playing/+page.svelte
│   │   ├── queue/+page.svelte
│   │   ├── downloads/+page.svelte
│   │   ├── diagnostics/+page.svelte  # Hidden — command palette only
│   │   └── settings/+page.svelte
│   ├── app.css                     # TailwindCSS v4, dark theme, scrollbar, range inputs
│   ├── fonts.css                   # Self-hosted @font-face (static/fonts/*.woff2)
│   └── app.html                    # HTML shell
├── src-tauri/
│   ├── src/
│   │   ├── main.rs                 # Tauri entry point
│   │   ├── lib.rs                  # Module declarations + 124 registered IPC commands in generate_handler![], stream:// cover:// protocols, panic hook
│   │   ├── db.rs                   # SQLite schema (11 app tables + 3 FTS5 virtual tables), Mutex<Connection>
│   │   ├── error.rs                # AppError enum (Serialize, Display, From impls)
│   │   ├── subsonic_client.rs      # (in resonance-core) SubsonicApi / JukeboxApiClient traits + SubsonicClient impl + typed structs
│   │   ├── sync_engine.rs          # (in resonance-core) SyncEngine<'a, C: SubsonicApi> — batched, resumable, cancellable
│   │   ├── queries/                # albums, artists, tracks, playlists, search, sort (+ row mappers)
│   │   ├── commands/               # sync, queue, playlists, download, scrobble, play_stats, jukebox, privacy, lyrics, discovery, token, …
│   │   ├── stream_protocol.rs      # stream:// + SSRF-hardened remote artist-image fetch
│   │   ├── cover_cache.rs          # 100 MB LRU cover cache
│   │   ├── download_manager.rs     # resume, parallel, TTL sweep, size cap
│   │   ├── mpris.rs                # MPRIS (Linux D-Bus) + SMTC (Windows) + MPNowPlayingInfoCenter (macOS) via souvlaki
│   │   ├── star.rs                 # star_entity + star_entity_cmd
│   │   └── rating.rs               # rating commands
│   ├── Cargo.toml                  # tauri 2, rusqlite (bundled), reqwest, tokio, mpris-server, souvlaki, opus-decoder
│   ├── capabilities/               # Tauri v2 capability files
│   ├── tauri.conf.json             # Tauri config (devUrl: localhost:3000, bundle.targets: "all", static CSP)
│   └── build.rs                    # tauri_build::build()
├── opencode.json                   # OpenCode config (ponytail plugin)
├── .opencode/skills/               # UI/UX Pro Max skill
├── svelte.config.js                # adapter-static, SPA fallback
├── tsconfig.json                   # strict: true, noUncheckedIndexedAccess: true
├── vite.config.js                  # Port 1420, vitest config
└── package.json                    # Svelte 5, TailwindCSS v4, vitest
```
