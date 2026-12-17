# 10 — Flush-time fetch for no-snapshot adds (ticket 07 layer 2)

Status: done
Type: task
Blocked by: 09

## Goal

Mitigate the remaining no-snapshot window at replay: for a queued **add** with no
`baseTrackIds`, fetch the playlist once during flush and add the track only if it is
absent. Add-only; remove, rename and reorder stay best-effort. This is layer 2 of the
decision in [`07-adoption-options-memo.md`](07-adoption-options-memo.md) and builds on
the persisted capture from [ticket 09](09-server-snapshot-capture.md).

Implementation starts only after the plan review of this ticket.

## Current state (verified by symbol)

- `core/src/outbox.rs::snapshot_ids` reads `baseTrackIds` from the payload.
- `core/src/outbox.rs::check_conflicts` iterates pending playlist rows, skips any row whose
  payload has no snapshot (`let Some(snapshot) = snapshot_ids(...) else { continue };`),
  probes `playlist_track_ids` only for snapshot-carrying playlists, and returns
  `ConflictPlan { discard, proceed }`. A transient probe error sets `proceed = false` and
  aborts the whole flush; a permanent error discards the playlist; a mismatch discards it.
- `core/src/outbox.rs::flush_inner` calls `check_conflicts` before taking the DB lock,
  applies `discard`, then calls `execute_mutation` per remaining row in FIFO order.
- `core/src/outbox.rs::execute_mutation`'s `playlist_add_tracks` arm parses
  `AddTracksPayload { track_ids }` and calls
  `api.add_track_to_playlist(auth, &row.entity_id, tid)` for every id, unconditionally.
- `OutboxApiClient::playlist_track_ids` is the only server read flush owns;
  `SubsonicClient` implements it with `get_playlist(..).map(|songs| ids)`.
- `core/src/outbox.rs`'s `TestOutboxApi` serves `playlist_track_ids` from a
  `HashMap<String, Vec<String>>` with no way to inject an error.
- The pin `flush_without_snapshot_replays_best_effort` is a **rename** with no snapshot;
  its comment states that a fix must update it.
- Ticket 09 makes a snapshot present for every playlist the app has observed on this
  server. This ticket covers the residual: a playlist never observed, a failed snapshot
  write, or a discarded baseline.

## Design

### Seam: grow `ConflictPlan`, do not fetch in `execute_mutation`

`check_conflicts` is already the phase that performs every server read without holding
the DB lock, and `flush_inner` already carries its result. Adding a second map to that
plan keeps `execute_mutation` a pure replay function, fetches at most once per playlist
rather than once per row, and makes the failure policy explicit in one place.

The plan becomes:

```rust
struct ConflictPlan {
    discard: Vec<String>,
    proceed: bool,
    /// Layer 2: current server ids for a no-snapshot playlist that has at
    /// least one queued add. Used only by the add arm (add-if-absent).
    fetched_add_ids: HashMap<String, Vec<String>>,
}
```

`check_conflicts` is restructured into an order-independent two-phase pass (the current
`checked` vector disappears):

1. group pending playlist rows into `base_by_playlist: HashMap<String, Vec<String>>`
   (first `baseTrackIds` found wins) and `add_playlists: HashSet<String>`;
2. for each playlisted id: if it has a base, run the existing probe and mismatch/error
   logic unchanged; if it has no base and appears in `add_playlists`, fetch
   `playlist_track_ids` once and store the result in `fetched_add_ids`; if it has no base
   and only destructive/rename rows, do nothing (exactly today's behaviour).

The probe semantics are preserved: a transient probe error still sets `proceed = false`,
which is safe because with `proceed = false` nothing is executed and the fetched map is
unused. A playlist with both a base-carrying row and a base-less row follows the base
path, so the fetched map never weakens the stronger check.

`execute_mutation` gains `fetched_add_ids: &HashMap<String, Vec<String>>`. Only the
`playlist_add_tracks` arm reads it; a playlist absent from the map runs the existing loop
unchanged.

### Kinds: add only

- **Add** — solved. The server adds by track id, and the fetched list is the pre-add
  server state, so membership is exact.
- **Remove** — unchanged. `RemoveTracksPayload` carries indexes; the replay is
  index-based (`remove_track_from_playlist`). A fetch cannot repair an index computed
  against a changed order; it needs a pre-image id.
- **Rename** — unchanged. `RenamePayload` carries only the new name, and conflict
  detection compares ids only (ticket 08).
- **Reorder** — unchanged. The payload has the new order but no baseline; replay is
  clear+append.

The add arm carries a comment stating this split (and the destructive residue) so the
ceiling is visible in code, not only in the ticket. `check_conflicts`'s no-snapshot branch
carries the same one-line comment above the fetch.

### Failure policy: best-effort, never widen the abort

A failed `playlist_track_ids` in the layer-2 branch logs and leaves no entry: the add
replays exactly as today. It must **not** set `proceed = false` — that would turn a server
hiccup on a previously working no-snapshot playlist into a stalled flush, and layer 2 was
never a guarantee. This applies to permanent errors too: a deleted playlist then fails
permanently in `execute_mutation` and is dropped, the same end state as today. The
snapshot-present probe keeps its existing semantics (transient → abort, permanent →
discard) untouched. The contrast is documented in the branch comment.

### Idempotence

When a fetched list exists, the add arm seeds a `HashSet<&str>` from it and, for each
payload id, skips it if already present (and therefore also dedupes repeated ids within
the payload); otherwise calls the API. A retried partially-applied batch add therefore
never duplicates. Without a fetched list the arm is byte-for-byte the current loop, so
snapshot-carrying adds are unaffected. `execute_mutation`'s existing `ponytail:` comment
about multi-element partial replay stays true: the dedupe handles the add case only.

### The pin

`flush_without_snapshot_replays_best_effort` is a rename-only playlist, so
`add_playlists` is empty and no fetch happens; the code path is identical to today and the
test passes **untouched**. A new no-snapshot add test covers the changed behaviour. The
pin's comment still documents the rename/remove/reorder ceiling, which this ticket does
not lift.

### Implementation surface

- `src-tauri/core/src/outbox.rs` — `ConflictPlan`, `check_conflicts`, `flush_inner`
  call site, `execute_mutation` (signature + add arm), tests.
- No frontend change: the fetch and dedupe are entirely Rust-side. No new command, no
  schema change, no TS test change.
- No change to `is_permanent`, backoff, `OfflineApiClient` or `snapshot_ids`.

## Tests

- `TestOutboxApi` gains `playlist_ids_error: Mutex<Option<String>>` (returned as
  `AppError::Network`) and a call counter, so a test can force a fetch failure and another
  can assert one fetch per playlist.
- `flush_no_snapshot_add_skips_track_already_on_server`: queued add of `t1`, server list
  contains `t1` → `api.playlists.added` stays empty, the row is deleted, `flushed == 1`.
- `flush_no_snapshot_add_applies_absent_track`: server list lacks `t1` → one add call.
- `flush_no_snapshot_add_dedupes_payload`: payload `["t1","t1"]`, empty server → one call.
- `flush_no_snapshot_add_fetch_error_falls_back`: injected error → the add still happens,
  the row is deleted, `conflicts` is empty (proves no `proceed = false`).
- `flush_no_snapshot_rename_does_not_fetch`: the pin's shape; call counter is zero.
- `flush_snapshot_probe_transient_error_aborts`: a base-carrying row plus an injected
  error → nothing flushed, the row remains. This adds coverage for the existing
  `proceed = false` branch (currently untested) and pins the contrast with layer 2.
- `flush_without_snapshot_replays_best_effort` — untouched; name it in the PR body.
- Gates: `cargo test -p resonance-core`, `cargo test -p resonance`,
  `cargo clippy --workspace --all-targets`, `cargo fmt --check`,
  `npx prettier --check`, `bash scripts/check-core-is-shell-free.sh`.

## Docs

- `docs/adr/0004-durable-offline-outbox.md` — a dated addendum: no-snapshot adds are
  mitigated by a flush-time fetch with add-if-absent, best-effort on fetch failure;
  remove/rename/reorder remain the documented ceiling. Do not rewrite the original.
- The in-code comments named above are the primary documentation; the module header of
  `outbox.rs` gains one sentence naming the add-only mitigation.
- `offline-outbox.ts` / `playlist-op-queue.ts` comments that still say "no snapshot ⇒
  best-effort" are narrowed to "no snapshot ⇒ adds are checked at flush; other kinds are
  best-effort".
- No ticket 08 material.

## Out of scope

- Name pre-images, name comparison, or any part of ticket 08.
- Fetching for remove/rename/reorder, or using fetched ids to rewrite remove indexes.
- Layer 3 (refuse to enqueue) — deferred by the 07 decision.
- Persisting fetched ids in the database. Every flush re-fetches; the window is one flush.
- Changing the `proceed = false` blast radius or `is_permanent`/backoff semantics.
- Any `playlist_tracks` read as a baseline.

## Definition of done

- [ ] `ConflictPlan` carries fetched add ids; one fetch per no-snapshot playlist with an
      add; no fetch for rename/remove/reorder-only playlists.
- [ ] Add arm is add-if-absent with payload dedupe; other arms unchanged.
- [ ] Fetch failure is best-effort and never aborts the flush.
- [ ] The pin is untouched and still passes; the new tests are named in the PR body.
- [ ] Comments state the add-only scope and the destructive residue in code.
- [ ] Gates green; no TS or schema change.

## Risks

- **Fetch/write race:** another client can add the track between the fetch and the add;
  the duplicate is possible. This is a mitigation, not a guarantee.
- **Partial/odd server list:** if `get_playlist` under-reports, the add can duplicate
  (never lose data); if it over-reports, a legitimate add can be skipped. Both are
  accepted under best-effort.
- **One extra read per no-snapshot playlist per flush**; bounded by pending playlists and
  only on reconnect.
- **Order of operations:** the dedupe does not repair an index-based remove later in the
  same playlist; the remove remains best-effort, as documented.
- **HashMap iteration order** replaces the old `checked` order; the abort outcome is
  unchanged, but any test must assert the outcome, not which playlist was probed first.

## Comments

2026-12-17 — Implemented. `ConflictPlan.fetched_add_ids` + two-phase `check_conflicts`,
add-if-absent/dedupe in `execute_mutation`'s add arm, best-effort fetch failure,
`TestOutboxApi` error/call-counter hooks. New tests:
`flush_no_snapshot_add_skips_track_already_on_server`,
`flush_no_snapshot_add_applies_absent_track`, `flush_no_snapshot_add_dedupes_payload`,
`flush_no_snapshot_add_fetches_once_per_playlist`,
`flush_no_snapshot_add_fetch_error_falls_back`,
`flush_no_snapshot_rename_does_not_fetch`, `flush_snapshot_probe_transient_error_aborts`.
Pin `flush_without_snapshot_replays_best_effort` untouched. ADR-0004 addendum added;
module/arm comments updated.
