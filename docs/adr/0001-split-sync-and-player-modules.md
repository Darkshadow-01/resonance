# 0001-split-sync-and-player-modules

We split `sync.rs` (548-line god module) into three focused modules and extract a pure `QueueManager` from the player store. This is driven by testability: the Rust backend has zero tests because `sync.rs` mixes HTTP, DB, and event emission in one function, and the player store's queue logic is untested because tests re-implement copies instead of testing the real code.

**sync.rs split:**

- `subsonic_client.rs`: concrete async struct with URL builder, API deserialization structs, and HTTP methods. Not a trait — one adapter (real HTTP), no testability gain from mocking it.
- `sync_engine.rs`: orchestration module taking a DB trait (`Mutex<Connection>` wrapped). Public `sync_all()` entry point with four private helpers (`sync_artists`, `sync_albums`, `sync_tracks`, `sync_playlists`). Progress via callback trait, not Tauri `AppHandle`.
- `star.rs`: single `star_entity(id, entity_type, star: bool)` function replacing two structurally identical functions.

**QueueManager extraction:**

- Class shape (stateful, long-lived mutable state).
- Owns: `queue: QueuedTrack[]`, `currentIndex: number`, `shuffle: boolean`, `repeat: 'off'|'all'|'one'`.
- Methods: `playTrack`, `next`, `prev`, `toggleShuffle`, `toggleRepeat`, `addToQueue`, `removeFromQueue`, `reorderQueue`.
- `next()` returns `QueuedTrack | null` (explicit contract, no hidden state reads).
- Repeat-one: returns same track (QueueManager is navigation authority).
- `QueuedTrack`: minimal type `{ id, url, title, artist, duration }`.
- URL construction stays in PlayerStore (reads auth, maps `TrackRow` → `QueuedTrack`).
- QueuePanel works through PlayerStore (one dependency path).

## Subsequent Changes (2025-09-09)

- **sync.rs folded into commands/sync.rs**: Root `sync.rs` (24-line passthrough) was deleted. `start_sync` now lives in `commands/sync.rs` alongside `run_delta_sync` and `update_auth`. `AuthState` remains in `commands/sync.rs` (cross-cutting but pragmatic).
- **SubsonicApi split into SyncApiClient + StarApiClient**: Single `SubsonicApi` trait violated ISP. `SyncApiClient` (7 methods) is used by `SyncEngine`. `StarApiClient` (2 methods) is used by `star.rs`. `SubsonicClient` implements both via separate `impl` blocks.
- **Shared test mocks**: `test_helpers.rs` provides `SyncMockApi` and `StarMockApi` shared across `sync_engine.rs` and `star.rs` test modules.
- **PlaybackRouter deepened**: Accepts `AuthLike`/`DownloadsLike` via constructor (dependency injection). Removed `resolveQueuedSource` (pure passthrough). 6 tests added.
- **SubsonicClient deserialization tests**: 8 tests with JSON fixtures covering artists, album list, playlists, error responses, and `build_url`.
