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

- `subsonic_client.rs` — API client, HTTP, auth URL construction
- `sync_engine.rs` — Library sync orchestration (generic over SubsonicApi trait)
- `queries.rs` — Read-only DB queries for UI consumption
- `star.rs` — Star/unstar logic (server + local DB)
- `audio_engine.rs` — Audio playback (rodio)
- `audio_commands.rs` — Tauri IPC wrappers for audio
- `db.rs` — Schema, migrations, connection state
- `error.rs` — AppError enum with Serialize

### Frontend services

- `auth.ts` — Token generation, secure storage CRUD
- `subsonic.ts` — URL builder, ping
- `sync.ts` — Tauri IPC wrapper for sync
- `queries.ts` — Tauri IPC wrappers for all library queries
- `star.ts` — Tauri IPC wrapper for star/unstar
- `coverart.ts` — Cover art URL builder
- `error.ts` — Error type mapper

### Frontend stores

- `auth.svelte.ts` — Auth state singleton (Svelte 5 runes)
- `player.svelte.ts` — Playback state, delegates to QueueManager
- `queue_manager.ts` — Pure state machine (no DOM, no IPC)

### IPC boundary

- 17 Tauri commands registered in lib.rs
- Frontend invokes via @tauri-apps/api/core invoke()
- All commands take State<'_, DbState> or State<'_, AudioEngine>
- Commands return AppResult<T> (tagged union serialized)

## Data Flow

```
Subsonic Server
    ↓ (HTTP API)
SubsonicClient (Rust)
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
    → QueueManager.playTrack(target, queuedTracks)
    → HTMLAudioElement.src = streamUrl
    → audio.play()
    → timeupdate/ended events drive state updates
```
