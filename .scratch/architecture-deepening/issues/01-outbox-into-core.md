# 01 — Move the durable outbox into the core

Status: done
Type: task
Blocked by: none

## Goal

`resonance-core` owns the durable offline write path. The Tauri commands become signatures and
`State` injection; the 32 existing tests move unchanged.

This is a **move**, not a rewrite. Same SQL, same backoff values, same payload shapes, same
string-sniffing `is_permanent` rule, same error messages.

## Current state (verified)

- `src-tauri/src/commands/offline_outbox.rs` — 1,628 lines.
  - Production: 1–721. Tauri-only: the three commands at 277–308 and 702–721 plus `State`.
  - Tests: 723–1628, **32** `#[test]`/`#[tokio::test]`.
- The table already lives in core: `src-tauri/core/src/db.rs:184–200`.
- The trait is already narrow: `OutboxApiClient` at 331–356, implemented for the core-owned
  `SubsonicClient`.
- The local write helpers live in the shell: `src-tauri/src/commands/playlists.rs:76–187`.

## Move

Into `src-tauri/core/src/outbox.rs` (new; add `pub mod outbox;` to `core/src/lib.rs`):

- constants and payload types: `BACKOFF_*`, `MAX_ATTEMPT`, `Mutation`, payload structs (71–106);
- `backoff_sec`, `is_permanent`, `now_sec`;
- `validate` (135–186), `apply_local_change` (191–238), `enqueue_mutation_inner` (241–272),
  `clear_mutations_for_server_inner`;
- `OutboxApiClient` + its `impl for SubsonicClient` (trait and type are both core-owned, so the
  impl must move with it);
- `PendingMutation`, `load_pending`, `check_conflicts`, `discard_playlist`, `execute_mutation`,
  `record_failure`, `flush_inner`;
- `FlushReport`.

Also into the same module, from `commands/playlists.rs:76–187`: `local_rename_playlist`,
`local_delete_playlist`, `local_add_track`, `local_remove_track`, `local_reorder_playlist`,
`local_track_count`. The four named in the decision are shorthand; the outbox calls all six, and
leaving delete/remove behind would keep the transaction split. They become `pub` so the shell's
online playlist commands call `resonance_core::outbox::local_*`.

Stays in `src-tauri/src/commands/offline_outbox.rs`:

- the three `#[tauri::command]` functions (enqueue, clear, flush) and their argument checks;
- `lock_conn` / `DbState` resolution. Core takes `&Mutex<Connection>` (or `&Connection` where no
  lock is needed) and `server_id: &str`; it never sees `DbState`.

## Interface (design)

```rust
// core/src/outbox.rs
pub fn enqueue(conn: &mut Connection, server_id: &str, mutation: Mutation) -> AppResult<i64>;
pub fn clear_for_server(conn: &Connection, server_id: &str) -> AppResult<usize>;
pub async fn flush(
    conn: &Mutex<Connection>,
    api: &impl OutboxApiClient,
    auth: &AuthConfig,
) -> AppResult<FlushReport>;
```

The shell wrappers resolve the active server and lock exactly as today. No behaviour changes.

## Tests

- Move the 32 tests verbatim. They already construct an in-memory SQLite connection and a mock
  client; only paths and imports change.
- Keep the test count: 32 in, 32 out. Record the number in the PR body.
- Add one test proving the moved helpers are reachable from the online path (rename a playlist
  through `core::outbox::local_rename_playlist` and read it back), only if the move leaves no
  caller coverage.

## Docs

- `src-tauri/core/src/lib.rs` module list gains `outbox`.
- No ADR: ADR-0011 rule 3 already decides that behaviour lives in the core, and ADR-0004 decides
  the outbox is durable. This PR executes both.

## Out of scope

- Replacing `is_permanent`'s string check with a typed `RetryClass`.
- Changing backoff, conflict, or dead-letter behaviour.
- The no-snapshot conflict gap (ticket 07).
- Any TypeScript change.

## Definition of done

- `commands/offline_outbox.rs` contains only the three commands and their `State` plumbing.
- `commands/playlists.rs` defines no `local_*` write helper.
- `cargo test -p resonance-core` and `cargo test -p resonance` pass; 32 outbox tests present.
- `cargo tree -p resonance-core` has no `tauri` edge (CI already checks this).
- No diff outside the two Rust crates.

## Risks

- The `OutboxApiClient` impl must move with the trait; leaving it in the shell fails the orphan
  rule. Do not work around that with `#[allow]`.
- `flush_inner` takes `&Mutex<Connection>` today. Keep it, so the lock ordering and the
  "never hold across await" comment move unchanged.

## Inventory amendments (found during implementation)

The Move list above was incomplete; the implementation followed the code. The PR body records
the detail.

- `upsert_playlist_row` also moved: `execute_mutation` calls it for `playlist_create`, so the
  core cannot compile without it. It is `pub` in `core::outbox`.
- `compact_positions` (private) moved with `local_remove_track` and stays private in
  `core::outbox`.
- `clear_for_server` is a verbatim extraction of the inline DELETE that used to live in the
  `clear_mutations_for_server` command. There was no `clear_mutations_for_server_inner`.
- `enqueue_mutation_inner` and `flush_inner` keep their names. The Interface sketch's
  `enqueue`/`flush` were not used because the 32 moved tests call the inner names.
