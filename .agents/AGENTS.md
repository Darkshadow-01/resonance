# Resonance — Agent Conventions

## Project Overview

Resonance is a premium, local-first Subsonic/Navidrome desktop client built with Tauri v2 + SvelteKit (Svelte 5) + TypeScript + Rust + SQLite.

## Domain Context

Read `CONTEXT.md` for domain terminology. Key terms:

- **Track**: Single audio file. Avoid: song, item, entry
- **Album**: Collection of Tracks by one Artist. Avoid: record, release
- **Artist**: Creator of Albums. Avoid: band, musician
- **Playlist**: Persistent curated list on server. Avoid: list, collection
- **Queue**: Ephemeral playback list in memory. Avoid: playlist
- **Sync**: Fetching metadata from server to local SQLite. Avoid: refresh, update
- **Star/Unstar**: Marking favorites. Avoid: favorite, like, save
- **Stream URL**: Authenticated audio URL. Avoid: audio URL, playback URL

## Tech Stack

- **Frontend**: SvelteKit (Svelte 5 Runes), TypeScript, TailwindCSS v4, Vite 6
- **Backend**: Rust, Tauri v2, rusqlite (bundled), reqwest, rodio (inactive)
- **Database**: SQLite with FTS5
- **Testing**: Vitest (TypeScript), cargo test (Rust)
- **Tools**: ponytail (YAGNI), graphify (knowledge graph), ui-ux-pro-max (design), rtk (token compression)

## Code Style

### TypeScript

- Strict mode enabled
- `noUncheckedIndexedAccess: true`
- Svelte 5 runes: `$state`, `$derived`, `$effect`, `$props`
- No `any` types
- Services are thin IPC wrappers around `invoke()`
- Stores use Svelte 5 runes (not stores API)
- Components use `$props()` for inputs

### Rust

- `AppError` enum for all error types (implements `Serialize`)
- `AppResult<T>` type alias
- Inner functions take `&Mutex<Connection>` for testability
- Tauri commands are thin wrappers around inner functions
- Tests use in-memory SQLite

### General

- No comments unless non-obvious constraints
- No abstractions without 2+ consumers
- Prefer existing libraries over new code
- Keep diffs narrow
- No analytics or tracking

## File Structure

### Frontend (`src/`)

- `routes/` — SvelteKit pages (SPA mode)
- `lib/stores/` — Svelte 5 rune stores (auth, player, queue_manager)
- `lib/services/` — Thin IPC wrappers
- `lib/components/` — Reusable UI components
- `lib/types/` — Zod schemas
- `lib/utils/` — Pure utility functions

### Backend (`src-tauri/src/`)

- `lib.rs` — Module declarations + command registration
- `db.rs` — SQLite schema and connection state
- `subsonic_client.rs` — API client with typed structs
- `sync_engine.rs` — Library sync orchestration
- `queries.rs` — Read-only DB queries
- `star.rs` — Star/unstar logic
- `audio_engine.rs` — Audio playback (currently inactive)
- `audio_commands.rs` — Audio IPC commands
- `error.rs` — Error types

## Testing

- **TypeScript**: `npm test` (vitest)
- **Rust**: `cargo test` (from src-tauri/)
- **Type check**: `npm run check` (svelte-check)
- **Coverage**: 68 TS tests, 18 Rust tests

## Git

- Conventional commits preferred
- One focused diff per commit
- No secrets in commits
- Update docs when behavior changes

## Security

- Credentials in secure storage only (tauri-plugin-secure-storage)
- No secrets in source, logs, or SQLite
- TLS preferred (HTTP shows warning)
- Token auth only (password never persisted)

## Performance

- Navigation < 100ms
- Search < 50ms (FTS5)
- All reads from local SQLite
- Network calls only for streaming and sync
