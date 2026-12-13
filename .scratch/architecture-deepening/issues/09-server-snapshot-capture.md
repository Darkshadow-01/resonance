# 09 — Persist the server-observed playlist snapshot (ticket 07 layer 1)

Status: done
Type: task
Blocked by: none

## Goal

Close the **capture** half of ticket 07's no-snapshot conflict gap: a queued playlist
mutation should carry the last track order the server actually reported as `baseTrackIds`,
not only one captured because the playlist page happened to be opened this session.

This is layer 1 of the decision in
[`07-adoption-options-memo.md`](07-adoption-options-memo.md). Layer 2 (flush-time fetch,
add-only) is ticket 10 and reads the same data. The rename blind spot is ticket 08 and is
**out of scope**.

Implementation starts only after the plan review of this ticket.

## Current state (verified by symbol)

- `src/lib/services/offline-outbox.ts` owns a module-level `snapshots` Map (not persisted,
  cleared on server switch/logout/wipe) with `registerPlaylistSnapshot`,
  `getPlaylistSnapshot`, `setPlaylistSnapshot`, `deletePlaylistSnapshot`,
  `clearPlaylistSnapshots`.
- The only writer is `src/routes/playlist/[id]/+page.svelte::reload`, which calls
  `getPlaylistTracks` then `registerPlaylistSnapshot(playlistId, tracks.map(t => t.id))`.
- `getPlaylistTracks` invokes `get_playlist_tracks`; the core `queries::get_playlist_tracks`
  refreshes smart playlists and then `get_playlist_tracks_inner` reads `playlist_tracks`
  joined to `tracks`. `playlist_tracks` is optimistically mutated at enqueue by
  `outbox::apply_local_change` (add/remove/reorder), so the page-seeded session snapshot
  is **not** guaranteed to be a server baseline once an op is queued.
- `src/lib/services/playlist-op-queue.ts::toEnvelope` attaches `baseTrackIds` only when
  `getPlaylistSnapshot` returns a list. `applySnapshot` updates the session map after a
  confirmed online mutation. `runPlaylistMutation` catches **any** `runOp` failure,
  enqueues, and toasts.
- Rust: `outbox::snapshot_ids` reads `baseTrackIds`; `outbox::check_conflicts` skips a row
  with no snapshot (`continue`); `ConflictPlan { discard, proceed }`; `flush_inner`
  probes, applies discards, then calls `execute_mutation` per row.
- The genuine observation points already exist: `SyncEngine::sync_playlists` fetches
  `get_playlists` then `get_playlist` per playlist and calls
  `queries::replace_playlist_snapshot` inside one transaction; a failed per-playlist fetch
  is skipped (that playlist keeps its previous rows). `queries::tracks::refresh_if_smart`
  fetches `get_playlist` and calls the same function for smart playlists.
- `db::SCHEMA` creates `playlists` and `playlist_tracks`; `init_db_at` re-runs `SCHEMA`
  on existing databases (so a new `CREATE TABLE IF NOT EXISTS` needs no migration
  function); `db::in_memory_db` runs `SCHEMA` too.
- `src-tauri/src/commands/playlists.rs` owns the online commands: each calls the server,
  then writes locally (`upsert_playlist_row`, `local_rename_playlist`,
  `local_delete_playlist`, `local_add_track`, `local_remove_track`,
  `local_reorder_playlist`).
- `src-tauri/src/commands/privacy.rs::WIPE_TABLES` enumerates the tables `wipe_all_data`
  clears; `assert_library_empty` iterates that list.
- `src/lib/tauri-web-shim.ts` has an explicit command map for the browser demo.

The memo's cited line numbers were re-checked at commit `22b1a1c` and still resolve to
the symbols above (the pin is still at the same location in `outbox.rs`). This ticket
cites symbols only.

## Design

### Schema: a dedicated ordered table

```sql
CREATE TABLE IF NOT EXISTS playlist_snapshots (
    server_id   TEXT NOT NULL DEFAULT '',
    playlist_id TEXT NOT NULL,
    position    INTEGER NOT NULL,
    track_id    TEXT NOT NULL,
    PRIMARY KEY (server_id, playlist_id, position)
);
```

Added to `db::SCHEMA`. No foreign key, mirroring `playlist_tracks` (the set-diff and the
delete paths order their deletes explicitly). No timestamp column: precedence is decided
by source, not age, and nothing consumes freshness.

**Why a table, not a JSON column on `playlists`:**

- Migration cost: a new table is one `CREATE TABLE IF NOT EXISTS` in `SCHEMA`, which
  `init_db_at` already re-runs on existing databases. A column on `playlists` needs an
  `ALTER TABLE` migration (the `migrate_rating_columns` pattern) or a table rebuild.
- Row size: a long playlist is already N ordered rows in `playlist_tracks`; the snapshot
  is the same shape, and every observation deletes and rewrites it anyway. A JSON blob
  would rewrite one large TEXT value per sync and cannot express the position ordering.
- Queryability: a future conflict/explain feature (and ticket 08's name pre-image if it
  ever wants to join) can query by `(server_id, playlist_id)` or by `track_id` without
  parsing JSON.
- Delete semantics: the playlist set-diff and `wipe_all_data` already delete per-row
  tables; there is no "clear a field" special case.

An empty server playlist has **no rows** and reads as `None`, not `Some([])`: an empty
baseline carries no information a layer-2 add-if-absent check cannot recover, and
distinguishing it would need a sentinel row or a second table. This is a documented
residue: an offline add immediately after a playlist is created online (before any sync)
is best-effort until ticket 10's fetch, then safe.

### Write API

In `core/src/queries/playlists.rs`, beside `replace_playlist_snapshot`:

```rust
pub fn replace_server_snapshot(
    conn: &rusqlite::Connection,
    server_id: &str,
    playlist_id: &str,
    track_ids: &[String],
) -> AppResult<()>;

pub fn get_server_snapshot(
    conn: &rusqlite::Connection,
    server_id: &str,
    playlist_id: &str,
) -> AppResult<Option<Vec<String>>>;

pub fn clear_server_snapshot(
    conn: &rusqlite::Connection,
    server_id: &str,
    playlist_id: &str,
) -> AppResult<()>;
```

`replace_server_snapshot` deletes the playlist's rows and re-inserts the non-empty ids in
order at positions `0..n`. It uses the caller's connection/transaction so it can never
drift from the `playlist_tracks` write it sits next to. `get_server_snapshot` orders by
`position` and returns `None` for zero rows. `clear_server_snapshot` is a plain delete.

The Tauri command wrappers live in `src-tauri/src/commands/playlists.rs` and resolve the
active server id (never a client-supplied one):

- `get_playlist_snapshot(playlist_id) -> Option<Vec<String>>`
- `save_playlist_snapshot(playlist_id, track_ids: Vec<String>) -> ()`

Both registered in `lib.rs`'s `generate_handler![]`. The frontend wrapper names are
`loadPersistedPlaylistSnapshot`, `resolvePlaylistSnapshot`, `savePlaylistSnapshot` in
`offline-outbox.ts`.

### Write points (exhaustive)

1. **`SyncEngine::sync_playlists`** — inside the existing transaction, immediately after
   `replace_playlist_snapshot(&tx, sid, pl.id, entries)`, call
   `replace_server_snapshot(&tx, sid, pl.id, &entry_ids(entries))`. A failed
   per-playlist `get_playlist` never reaches this code, so that playlist keeps its
   previous snapshot — accepted: a stale-but-real baseline is safer than none, and the
   next successful sync rewrites it. The set-diff gains
   `delete_missing(&tx, sid, "playlist_snapshots", "playlist_id", &keep)` so a playlist
   the server no longer reports loses its snapshot with its rows.
2. **`queries::tracks::refresh_if_smart`** — in the same lock scope as the existing
   `replace_playlist_snapshot` call, so the server response writes both tables.
3. **Successful online mutation** — `applySnapshot` in `playlist-op-queue.ts` already
   computes the expected post-op order for add/remove/reorder. After updating the session
   map, persist the same list with `savePlaylistSnapshot`. Rename does not change the
   order (no write); delete is cleared by the Rust command below. This is the TS-side
   write point the memo identified; it covers every surface that calls
   `runPlaylistMutation`, including `TrackRow`, `QueueHeader` and save-as-playlist.
4. **Flush replay** — `outbox::execute_mutation` updates the persisted baseline after each
   **successful** playlist server call: add appends the id that was actually sent, remove
   removes the index that was actually removed, reorder replaces with the payload order,
   rename is a no-op, delete clears, create writes nothing (empty = absent). This is
   required, not optional: without it the first successful flush leaves the persisted
   baseline at the pre-flush order, so the next offline mutation attaches a stale base and
   its own flush is discarded as a false conflict. On a partial flush the baseline
   advances exactly as far as the server did. A conflict discard clears the snapshot in
   `discard_playlist`: after a mismatch the old baseline is invalid, so the next op is
   honestly best-effort until the next sync.

**Not a write point:** `outbox::apply_local_change` (enqueue). Queued local intent must
never enter the baseline — this is the memo's central warning and the reason
`playlist_tracks` is not the source. The only place `playlist_tracks` seeds a snapshot is
not needed at all under this design.

**No registration at `TrackRow.svelte` / `QueueHeader.svelte` / `playlists/+page.svelte`.**
Those add surfaces inherit the persisted baseline once a sync (or the online mutation
write) has captured one. Adding registration there would capture the local optimistic
list and reintroduce the bug this ticket removes.

### Read point and precedence

`resolvePlaylistSnapshot(playlistId)` resolves in this order:

1. the persisted copy (`loadPersistedPlaylistSnapshot` → `get_playlist_snapshot`);
2. the session map (`getPlaylistSnapshot`);
3. `undefined`.

**The persisted copy wins when both exist.** It is the newer trust model, and the session
map is not authoritative: its only non-mutation writer is the playlist page, which seeds
it from `get_playlist_tracks` → `playlist_tracks`, a list `apply_local_change` mutates
optimistically. The persisted copy is written only from server responses or confirmed
post-op states at every point above, so it is never staler than a source that can contain
unconfirmed intent. The session map remains the fallback for a database upgraded from a
build that never wrote snapshots (before its first sync) and for a failed persist.

`toEnvelope` becomes async and awaits `resolvePlaylistSnapshot`; `create` skips the read
(no playlist id). `applySnapshot` becomes async: it awaits the resolved base, computes the
post-op list, updates the session map, and awaits `savePlaylistSnapshot`.

**Error handling:** the persist call must sit **outside** the `try/catch` that enqueues on
a failed `runOp`, or a snapshot-write failure would re-enqueue a mutation the server
already applied. The success path is: `runOp` in the try; on success, `applySnapshot` with
its own catch that logs via `sanitizeErrorMessage` and continues; then
`flushOfflineMutations`. `resolvePlaylistSnapshot` catches a failed command and falls
back to the session map / `undefined`, so a read failure can never block enqueueing.

### Lifecycle

- `playlist_snapshots` is `server_id`-scoped like every other table; a server switch or
  logout only clears the TS Map. Stale rows for an old server are unreachable (the read
  always uses the active server) and are removed by Delete All Data.
- Add `playlist_snapshots` to `WIPE_TABLES`.
- Online delete: `commands::playlists::delete_playlist` clears the snapshot after the
  server confirms, in the same lock scope as `local_delete_playlist`.
- Offline delete flush: the `playlist_delete` arm of `execute_mutation` clears it.
- Do **not** clear it at enqueue of a delete (`apply_local_change` is shared with the
  online path and with queued adds).

### Implementation surface

- `src-tauri/core/src/db.rs` — `SCHEMA`.
- `src-tauri/core/src/queries/playlists.rs` — the three functions + unit tests.
- `src-tauri/core/src/sync_engine.rs` — capture + set-diff.
- `src-tauri/core/src/queries/tracks.rs` — smart-refresh capture.
- `src-tauri/core/src/outbox.rs` — flush-replay advance + discard clear (+ tests).
- `src-tauri/src/commands/playlists.rs` — two commands, delete clear.
- `src-tauri/src/commands/privacy.rs` — `WIPE_TABLES`.
- `src-tauri/src/lib.rs` — registration.
- `src/lib/services/offline-outbox.ts` — persisted read/write helpers + resolve.
- `src/lib/services/playlist-op-queue.ts` — async `toEnvelope`/`applySnapshot`, persist.
- `src/lib/tauri-web-shim.ts` — `get_playlist_snapshot` / `save_playlist_snapshot`
  handlers for the demo.

## Tests

Core — `queries/playlists.rs`:

- `replace_server_snapshot` round-trips order; a second replace leaves no old rows.
- `get_server_snapshot` returns `None` for an unknown playlist and `None` for an empty
  list (documented residue above).

Core — `sync_engine.rs`:

- extend `sync_playlists_inserts_playlist_and_tracks` (or a sibling) to assert the
  snapshot equals the server order after a sync.
- a failed per-playlist `get_playlist` leaves the previously seeded snapshot unchanged.

Core — `queries/tracks.rs`:

- extend `refresh_smart_replaces_snapshot_from_server` to assert the snapshot table.

Core — `outbox.rs`:

- `enqueue_does_not_touch_server_snapshot`: seed snapshot `[a,b]`, then drive an add, a
  remove and a reorder through `enqueue_mutation_inner`; after each, `playlist_tracks`
  reflects the optimistic change while `get_server_snapshot` is still `[a,b]`. This is the
  central invariant.
- `flush_add_advances_server_snapshot`: flush an add, assert `[a,b,c]`.
- `flush_remove_advances_server_snapshot`: flush a remove, assert the index is gone.
- `flush_reorder_advances_server_snapshot`: flush a reorder, assert the new order.
- `flush_conflict_clears_server_snapshot`: a mismatch discards the rows and leaves no
  snapshot. Separate test from the advance cases: different behaviour, different assertion.
- `flush_partial_failure_keeps_last_confirmed_baseline`: a transient failure on the second
  of two rows leaves the snapshot at the first row's confirmed state.
- `flush_without_snapshot_replays_best_effort` is **not modified**: a raw row with no
  `baseTrackIds` still replays best-effort.

Shell — `commands/playlists.rs` / `privacy.rs`:

- the core `replace_server_snapshot` / `get_server_snapshot` round-trip is covered in
  `queries/playlists.rs`; the shell-only assertions are delete-clears and
  `wipe_library_rows` clears the table (seed it, assert via `WIPE_TABLES`). The command
  wrappers have no logic a `State` harness would exercise; registration is covered by the
  invoke-contract test.

TypeScript — `playlist-op-queue.test.ts`:

- with the session map empty and the persisted command returning `[a,b]`, the queued
  payload carries `baseTrackIds: ['a','b']`.
- with both present and different, the persisted copy wins (proves precedence).
- with neither, no `baseTrackIds` (the existing test stays true).
- `applySnapshot` invokes `save_playlist_snapshot` with the post-op ids for add / remove /
  reorder; a rejection does not enqueue and `runPlaylistMutation` still returns `true`.

TypeScript — `offline-outbox.test.ts`:

- `resolvePlaylistSnapshot`: persisted hit; persisted miss falls back to the session map;
  a rejected read falls back; neither returns `undefined`.

Gates: `cargo test -p resonance-core`, `cargo test -p resonance`,
`cargo clippy --workspace --all-targets`, `cargo fmt --check`,
`npx vitest run`, `npx prettier --check`, `bash scripts/check-core-is-shell-free.sh`.
The pin test and the existing 07 test count are untouched; any new test is named in the
PR body.

## Docs

- `docs/adr/0004-durable-offline-outbox.md` — append a dated addendum: the persisted
  server-observed snapshot is the capture source, `playlist_tracks` is never a baseline,
  and the no-snapshot case now means "never observed on this server". Do not rewrite the
  original accepted decision.
- `offline-outbox.ts` and `playlist-op-queue.ts` module comments — replace "playlist page
  not opened this session" with the persisted-then-session resolution.
- `outbox.rs` module/`check_conflicts` doc — same wording change.
- `CONTEXT.md` — add the "Server snapshot" term only if the glossary lacks it; no other
  change.
- No ticket 08 material.

## Out of scope

- Layer 2 (ticket 10): flush-time fetch and add-if-absent.
- The rename blind spot (ticket 08) — no name column, no name comparison.
- Backend injection of `baseTrackIds` into the enqueue payload (the read is TS-side by
  decision; revisit only if the read command proves racy).
- Refusing to enqueue without a snapshot (layer 3, deferred).
- Re-fetching the playlist after every online mutation (an extra RTT; the computed
  post-op order is persisted instead).
- Changing `playlist_tracks` semantics or `get_playlist_tracks`.
- Telemetry.

## Definition of done

- [x] `playlist_snapshots` exists for fresh and upgraded databases via `SCHEMA`.
- [x] All four write points persist; the `playlist_tracks` leak test passes.
- [x] Read precedence (persisted > session > none) is implemented and tested.
- [x] Flush advances the baseline on success and clears it on discard.
- [x] `flush_without_snapshot_replays_best_effort` is untouched.
- [x] Wipe, set-diff and delete clear the table.
- [x] Gates green; test count accounted for in the PR body.
- [x] Docs updated; no layer-2 or 08 code.

## Implementation record

Landed in `518e984`.

- Inventory: `resonance-core` 618 → **629 passed** (11 new, 3 ignored); shell
  `resonance` unchanged at **194 passed**; the two touched TS files 21 → **30 passed**;
  full `vitest` **1795 passed** across 132 files.
- Upgrade-path check (condition 1): there is no `user_version` mechanism anywhere in the
  core. `offline_mutations` and the rest of the post-launch tables enter only through
  `db.rs::SCHEMA`, which `init_db_at` re-runs unconditionally. Added
  `pre_snapshot_file_db_gains_playlist_snapshots_through_init_db_at` (file DB with the
  table dropped, reopened via `init_db_at`, data preserved, table functional), alongside
  the existing `legacy_file_db_gains_play_stats_through_init_db_at` precedent.
- `replace_server_snapshot` wraps delete+insert in `unchecked_transaction` when the caller
  is not already in one, so the command path cannot leave a half snapshot.
- Drift: one test-only hook (`TestOutboxApi::fail_add_at` + call counter) for the
  partial-failure case; no production deviation from the approved plan. The pin name is
  unchanged and its body was not edited.

## Risks

- **False conflict after a flush** if the replay advance is skipped — the reason it is a
  write point, with a dedicated test.
- **Snapshot write failure** is logged and does not fail the mutation; the next enqueue
  may use an older base, which can only discard (never clobber).
- **Duplicate add of a track already present** is collapsed by `applySnapshot`'s
  add-if-absent while the server may hold two copies; this already exists and is not
  worsened here.
- **Smart-playlist refresh** is best-effort; a failed refresh leaves the prior snapshot.
- **Upgraded database before its first sync** has no snapshots; the session-map fallback
  covers the session, otherwise layer 2 is the mitigation.
- **Long playlists** write N rows per observation (same order as `playlist_tracks`).
- **Scope creep into 08** is the main review risk: a name column does not belong here.
