# Architecture Decisions

## Frontend Architecture

- **Framework**: SvelteKit with adapter-static (SPA mode)
- **State**: Svelte 5 runes ($state, $derived, $effect)
- **Styling**: TailwindCSS v4, dark theme (#000000 background)
- **Build**: Vite 6, port 1420
- **TypeScript**: Strict mode, noUncheckedIndexedAccess

## Backend Architecture

- **Runtime**: Tauri v2 (Rust)
- **Database**: rusqlite (bundled SQLite)
- **HTTP**: reqwest with JSON support
- **Audio**: native engine in `src-tauri/src/audio/` — symphonia decode + cpal output, gapless/crossfade/EQ/ReplayGain (ADR-0005)
- **Auth**: tauri-plugin-secure-storage

## Module Boundaries

### Rust modules

- `subsonic_client.rs` — API client, HTTP, auth URL construction. Defines `SyncApiClient` and `StarApiClient` traits with `SubsonicClient` concrete impl. ~20 serde deserialization structs with tests.
- `sync_engine.rs` — Library sync orchestration (generic over `SyncApiClient`). Public `sync_all()` + `delta_sync()` entry points with private helpers.
- `star.rs` — Star/unstar logic (server + local DB), generic over `StarApiClient`.
- `commands/sync.rs` — `AuthState` (cross-cutting concern) + `start_sync` + `run_delta_sync` + `update_auth` Tauri commands.
- `commands/download.rs` — 13 download Tauri commands (delegates to DownloadManager).
- `queries/` — Read-only DB queries for UI consumption.
- `db.rs` — Schema, migrations, connection state.
- `error.rs` — AppError enum with Serialize.
- `download_manager.rs` — Offline download management, LRU eviction, cache lifecycle.
- `audio/` — Decode/output engine, DSP (EQ, ReplayGain, crossfade, gapless rule), transport.
- `commands/audio_engine.rs` — Tauri commands behind `RustAudioController` (`audio_engine_start`, load, play, pause, seek, volume, …).
- `stream_protocol.rs` — Credential-free `stream://` protocol for the HTML fallback.
- `mpris.rs` — Desktop media controls.
- `test_helpers.rs` — Shared mock types (`SyncMockApi`, `StarMockApi`) for test modules.

### Frontend services

- `auth.ts` — Salt generation and secure-storage CRUD; MD5 token derivation is delegated to Rust (`derive_subsonic_token`)
- `subsonic.ts` — URL builder, ping
- `sync.ts` — Returns `{ ok, error? }` result (no UI coupling)
- `queries.ts` — Tauri IPC wrappers for all library queries
- `star.ts` — Tauri IPC wrapper for star/unstar
- `playlists.ts` — Tauri IPC wrappers for playlist CRUD + OpenSubsonic extensions
- `coverart.ts` — Cover art URL builder
- `prefs.ts` — Playback preferences (volume, speed, require-HTTPS, etc.)
- `download.ts` — Download service wrappers
- `scrobble.ts` — Scrobble enqueue/flush wrappers
- `error.ts` — **not present as a standalone module**; error mapping lives in `subsonic_client.rs` (`user_facing_auth_message` / `user_facing_api_message`) and UI catch blocks

### Frontend stores

All stores use the **factory + singleton** pattern: constructor injection for testability, production singleton for convenience.

- `auth.svelte.ts` — Auth state. `AuthDependencies` interface (loadCredentials, clearCredentials, updateAuth). `createAuthStore(deps)` factory. Singleton `auth`. Must call `init()` once at bootstrap (`+layout.svelte`). Concurrency guard prevents duplicate init.
- `downloads.svelte.ts` — Download state. `DownloadsDependencies` interface (6 download service functions). `createDownloadStore(deps)` factory. Singleton `downloads`. `init()` registers Tauri event listener (no-op if already initialized). `destroy()` cleans up.
- `toast.svelte.ts` — Toast notifications. Pure state, no dependencies. `createToastStore()` factory. Singleton `toast`.
- `sync-progress.svelte.ts` — Sync progress state. Pure state, no dependencies. `createSyncProgressStore()` factory. Singleton `syncProgress`.
- `player.svelte.ts` — Playback state, delegates to QueueManager + the `PlaybackRouter` interface (defined here, with `createDefaultRouter`). Accepts `PlayerDependencies` via constructor (already injectable).
- `queue_manager.ts` — Pure state machine (no DOM, no IPC).
- `audio_controller.ts` — `AudioController` interface plus `RustAudioController` (desktop default), `HtmlAudioController` (device-failure fallback), and `NativeAudioController` (mobile).

### Sync orchestrator

- `sync-orchestrator.ts` — `runSyncWithDeps(deps, options)` accepts injected auth/toast/syncProgress. `runSync(options)` is a convenience wrapper using production singletons. Testable via `runSyncWithDeps` with fakes.

### IPC boundary

- 89 Tauri commands registered in lib.rs
- Frontend invokes via @tauri-apps/api/core invoke()
- Commands take State<'_, DbState>, State<'_, AuthState>, or State<'_, DownloadManager>
- Commands return AppResult<T> (tagged union serialized)

## Data Flow

```
Subsonic Server
    ↓ (HTTP API)
SubsonicClient (Rust) — implements SyncApiClient + StarApiClient
    ↓ (deserialized structs)
SyncEngine
    ↓ (INSERT OR REPLACE)
SQLite (local)
    ↓ (SELECT queries)
Tauri Commands
    ↓ (IPC invoke)
Frontend Services
    ↓ (Svelte stores)
UI Components
```

## Playback Flow

```
User clicks track
    → PlayerStore.playTrack(track, queue)
    → PlaybackRouter.toQueuedTrack(track)          [data mapping]
    → QueueManager.playTrack(target, queuedTracks)  [state machine]
    → PlaybackRouter.resolveSource(track)           [local vs remote]
    → AudioController.setSrc(url)                   [selected controller]
    → AudioController.play()
    → engine events (Rust) or timeupdate/ended (HTML) drive state updates
```

Controller selection happens once auth and the viewport are known
(`+layout.svelte`): mobile binds `NativeAudioController`; desktop awaits
`RustAudioController.start()` and binds `HtmlAudioController` only if the engine
cannot open a device.

## Test Counts

- Rust: 680 tests (subsonic_client, sync_engine, star, queries, download_manager, audio/_, commands/_, etc.), measured 2026-10-24.
- TypeScript: 1,726 tests across 115 files (queue_manager, player, downloads, auth, subsonic, coverart, download service, prefs, playlists, queries, search, settings, login, TrackRow, FullPlayer, etc.), measured 2026-10-24.
