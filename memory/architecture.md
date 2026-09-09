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
- **Audio**: rodio (present but not active path)
- **Auth**: tauri-plugin-secure-storage

## Module Boundaries

### Rust modules

- `subsonic_client.rs` — API client, HTTP, auth URL construction. Defines `SyncApiClient` and `StarApiClient` traits with `SubsonicClient` concrete impl. ~20 serde deserialization structs with tests.
- `sync_engine.rs` — Library sync orchestration (generic over `SyncApiClient`). Public `sync_all()` + `delta_sync()` entry points with private helpers.
- `star.rs` — Star/unstar logic (server + local DB), generic over `StarApiClient`.
- `commands/sync.rs` — `AuthState` (cross-cutting concern) + `start_sync` + `run_delta_sync` + `update_auth` Tauri commands.
- `commands/download.rs` — 13 download Tauri commands (delegates to DownloadManager).
- `queries.rs` — Read-only DB queries for UI consumption.
- `db.rs` — Schema, migrations, connection state.
- `error.rs` — AppError enum with Serialize.
- `download_manager.rs` — Offline download management, LRU eviction, cache lifecycle.
- `test_helpers.rs` — Shared mock types (`SyncMockApi`, `StarMockApi`) for test modules.

### Frontend services

- `auth.ts` — Token generation, secure storage CRUD
- `subsonic.ts` — URL builder, ping
- `sync.ts` — Returns `{ ok, error? }` result (no UI coupling)
- `queries.ts` — Tauri IPC wrappers for all library queries
- `star.ts` — Tauri IPC wrapper for star/unstar
- `coverart.ts` — Cover art URL builder
- `error.ts` — Error type mapper

### Frontend stores

- `auth.svelte.ts` — Auth state singleton (Svelte 5 runes)
- `player.svelte.ts` — Playback state, delegates to QueueManager + PlaybackRouter
- `queue_manager.ts` — Pure state machine (no DOM, no IPC)
- `playback_router.ts` — Stream URL construction + local/remote routing. Accepts `AuthLike`/`DownloadsLike` via constructor (dependency injection).
- `audio_controller.ts` — `AudioController` interface + `HtmlAudioController` implementation (testable seam)
- `sync-progress.svelte.ts` — Sync progress state machine

### IPC boundary

- 30 Tauri commands registered in lib.rs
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
    → AudioController.setSrc(url)                   [DOM wrapper]
    → AudioController.play()
    → timeupdate/ended events drive state updates
```

## Test Counts

- Rust: 44 tests (subsonic_client: 8, sync_engine: 10, star: 5, queries: 8, download_manager: 13)
- TypeScript: 100 tests (queue_manager: 15, playback_router: 6, player: 4, downloads: 14, auth: 11, subsonic: 7, coverart: 5, download service: 11, error: 1, domain: 1)
