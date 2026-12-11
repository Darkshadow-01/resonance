# 07 — No-snapshot playlist conflict: adoption options

Status: needs-triage
Type: decision memo (no implementation)
Date: 2026-12-11
Scope: options 1, 5 and 4 from `07-no-snapshot-conflict.md`

## The gap, in one paragraph

A queued playlist mutation carries `baseTrackIds` only when
`src/lib/services/playlist-op-queue.ts::toEnvelope` finds a snapshot in the
in-memory map owned by `src/lib/services/offline-outbox.ts`. The only writer is
`src/routes/playlist/[id]/+page.svelte`, after `getPlaylistTracks`. At flush,
`core/src/outbox.rs::check_conflicts` reads that payload with `snapshot_ids`; when
it is absent the row is skipped (`continue`), and `flush_inner` replays it through
`execute_mutation` with no comparison against the server. The behaviour is pinned
by `flush_without_snapshot_replays_best_effort` (`core/src/outbox.rs:1550`,
committed `86f37fa`) and was a deliberate ceiling in ADR-0004.

## Eliminated (not re-litigated)

- **Option 2 (fetch at enqueue when online):** it cannot help, because the gap is
  the offline capture case.
- **Option 3 (local DB as baseline):** ADR-0004 rejects it; the local DB cannot
  observe other clients' edits.

## The survivors are layers, not rivals

Each layer narrows the same window: layer 1 improves **capture**, layer 2
mitigates **replay** when capture still failed, layer 3 **refuses** the residual
case. They can coexist; the question is how far each earns its cost.

### Layer 1 — option 1: persist a last-known server snapshot

**Behavioural change.** Persist the server's track order per `(server, playlist)`
at every genuine server observation, and have `toEnvelope` read that persisted
copy instead of only the session map.

The observation points already exist: `SyncEngine::sync_playlists` fetches each
playlist with `get_playlist` and calls `replace_playlist_snapshot`
(`core/src/sync_engine.rs:1420`, `:1496`), and the smart-playlist refresh does the
same (`core/src/queries/tracks.rs:156-164`). Each successful online playlist
mutation in `playlist-op-queue.ts::applySnapshot` also updates the current map and
would need to update the persisted copy.

Do **not** use the page's local `getPlaylistTracks` read as the source: that reads
`playlist_tracks`, which `apply_local_change` mutates optimistically at enqueue
(`core/src/outbox.rs`, the `playlist_add_tracks` / `playlist_remove_tracks` /
`playlist_reorder_tracks` arms). A snapshot persisted from it can include queued
local intent and is not a server baseline.

**Cost.** A small schema addition (a snapshot table keyed by server and playlist,
or a JSON column) plus a migration; one write per playlist per sync and per
successful online mutation. No UX change, no extra server read beyond sync.
Code size is moderate: store + read at enqueue + tests.

**Residue after this layer.**

- The ticket's known case: an op queued before the playlist was ever synced on
  this server.
- The session map is not persisted (`offline-outbox.ts:31`) and is cleared on
  server switch/logout (`clearPlaylistSnapshots`). After a restart or switch, an
  op made before the next sync still has no snapshot.
- Mutations from non-playlist surfaces never register one today: add-to-playlist
  from `TrackRow.svelte:122`, `QueueHeader.svelte:54` and the "save as playlist"
  loop in `playlists/+page.svelte:287`. Layer 1 covers them only once a sync has
  persisted a snapshot.
- A per-playlist `get_playlist` failure during sync is skipped
  (`sync_engine.rs:1449-1461`), so that playlist keeps its previous snapshot.
- **Rename blind spot (new finding):** `check_conflicts` compares only track ids
  (`server` vs `snapshot`). A concurrent rename that leaves the order unchanged is
  never detected, even with a snapshot. Layer 1 does not close this; it needs a
  name pre-image or server metadata. Tracked separately in
  [`08-rename-conflict-blind-spot.md`](08-rename-conflict-blind-spot.md).
- Playlist create has no target id and no snapshot; creating offline cannot be
  followed by an add because the id arrives only at flush.

**Interaction with the pin.** The core behaviour for a row that still has no
snapshot is unchanged, so `flush_without_snapshot_replays_best_effort` stays true
and must not be edited. Add capture tests at the new write/read points. Its comment
should eventually say "no snapshot" means "never observed on this server", not
"never loaded in this session".

### Layer 2 — option 5: fetch at flush and re-apply idempotently

**Behavioural change.** For pending playlist rows without a snapshot, fetch
`get_playlist` once per playlist during flush and re-apply per mutation kind.

**Which kinds it actually solves.**

- **Add:** yes. Fetch the current ids and add only when absent. The server API adds
  by track id (`add_track_to_playlist`), so this is implementable and also makes a
  retried partially-applied add idempotent (no duplicate).
- **Delete:** by playlist id; a fetch adds little, and deleting the intended id is
  already the right intent.
- **Remove:** no. `RemoveTracksPayload` carries only `indexes`, and the replay is
  index-based (`remove_track_from_playlist(auth, id, index)`, described as
  `songIndexToRemove` in `playlists.ts`). Against a changed server that index can
  remove the wrong track. It needs the pre-image id.
- **Rename:** no. `RenamePayload` carries only the new name, and the conflict check
  cannot see renames at all. It needs a pre-image.
- **Reorder:** no. `ReorderPayload` has the full new order but no baseline; replay
  is clear+append (`playlists.ts`), destructive against a changed server.

The ticket is right: "_Needs a baseline for rename/remove; does not solve them
alone._"

**Cost.** One extra server read per no-snapshot playlist per flush, only when that
playlist has pending rows. There is a failure-policy decision: `check_conflicts`
currently aborts the whole flush on a transient probe error (`proceed = false`), so
extending probes to previously-unprobed playlists widens that blast radius; the
alternative is to fall back to today's best-effort on fetch failure, which keeps
layer 2 a mitigation rather than a guarantee. No schema. Code is per-kind handling
in the plan or in `execute_mutation`.

**Residue.** Every destructive kind (remove, rename, reorder), plus anything that
races between the fetch and the write.

**Interaction with the pin.** The pin is a **rename**, so an add-only layer 2 does
not change its outcome: the pin still passes and still correctly documents the
ceiling for rename. Add a no-snapshot add test for the new behaviour. Only rewrite
the pin if layer 2 is extended to rename/remove/reorder, which is a conscious
replacement, not a silent pass.

**Seam in ticket 01's code (one paragraph, no design commitment).**
`flush_inner` already separates a no-DB-lock probe (`check_conflicts`, line 758)
from the discard plan and the per-row `execute_mutation` loop (line 772). The
absent-snapshot seam is literally the `continue` in `check_conflicts` where
`snapshot_ids` returns `None`; a fetch could slot in there. But the current plan
shape, `ConflictPlan { discard, proceed }`, can only discard a whole playlist,
while add-if-absent is a per-row execution decision. So either the plan grows
per-row safety/fetched ids in that branch, or the fetch moves into
`execute_mutation` for the no-snapshot kinds. Both are plausible; this memo takes
no position.

### Layer 3 — option 4: refuse to enqueue without a snapshot

**Behavioural change.** `runPlaylistMutation` refuses to queue when no snapshot is
available, and tells the user to open the playlist first.

**Exact trigger after layers 1 and 2.** A playlist the app has never successfully
observed on this server, with a remove, rename or reorder mutation made offline.
If the user can see the playlist, it was synced at some point, so layer 1 should
have a persisted snapshot; the remaining window is first-run-before-any-sync, a
failed per-playlist sync, or a failed snapshot write. That is _practically never_
for a visible playlist, and it is precisely the window where layer 2 cannot help
destructive kinds. If only add/delete matter, layer 3 has almost no remaining job.

**Cost.** Loses legitimate offline capability in that window. It also needs a new
rejection path: today `runPlaylistMutation` treats any `runOp` failure as
"offline" and enqueues (`playlist-op-queue.ts:161-168`), so "no snapshot" has to be
distinguished from "network failed" and given its own toast. Code size is small;
the product cost is the offline guarantee.

**Residue.** None for conflict safety, by construction.

**Interaction with the pin.** At the app boundary the pin's premise ("the row still
queues") becomes false. The core test remains true only for legacy rows or raw
enqueue, so keep it with a comment and add an enqueue-boundary test. This is a
conscious reframing, not a silent pass.

## DECISION (maintainer-confirmed, 2026-12-11)

- **Layer 1 — ADOPTED.** Persist a server-observed snapshot per
  `(server, playlist)` at sync, refresh, and successful-online-mutation points.
  The source is **never** `playlist_tracks`: optimistic mutation makes it unusable
  as a baseline. The schema choice (dedicated table vs JSON column) is deferred to
  the implementation ticket's plan review.
- **Layer 2 — INCLUDE, ADD-ONLY.** Fetch at flush for no-snapshot rows and add
  only if the track is absent. Remove, rename and reorder stay best-effort and
  must say so in code. Fall back to best-effort on a probe failure, which keeps
  this a mitigation, not a guarantee.
- **Layer 3 — DEFERRED.** Documented ceiling. Revisit only if the residue's
  destructive window proves real in practice.
- **The rename blind spot is separate.** A present snapshot still cannot detect a
  concurrent rename with an unchanged order; see
  [`08-rename-conflict-blind-spot.md`](08-rename-conflict-blind-spot.md).
- **Pin consequences.** Layer 1 and add-only layer 2 leave
  `flush_without_snapshot_replays_best_effort` true and untouched; they add capture
  and no-snapshot-add tests. Deferring layer 3 means no enqueue-boundary refusal
  test yet.
- **Implementation of layers 1 and 2 is a separate ticket**, to be planned later.
  This pass records documents only.

## Residual risk carried from ticket 05 (overlap)

Ticket 05 leaves a server-unresolvable fallback in `restoreQueue`
(`src/lib/stores/player.svelte.ts:2170`, `adoptQueueState(local, null)`) with no TS
test. It is a different code path from this gap, but the same shape: a best-effort
fallback when a server-side state cannot be established, in the reconnect/offline
lifecycle. A future restore/queue-flow rework is the trigger to add that regression
test; if 07's work touches the offline lifecycle, cover both in the same pass.

## References (verified in tree at this commit)

- `src/lib/services/playlist-op-queue.ts` — `toEnvelope`, `baseTrackIds`,
  `applySnapshot`.
- `src/lib/services/offline-outbox.ts` — in-memory `snapshots`,
  `registerPlaylistSnapshot`, `clearPlaylistSnapshots`.
- `src/routes/playlist/[id]/+page.svelte` — snapshot registration after
  `getPlaylistTracks`.
- `src/lib/components/Library/TrackRow.svelte`,
  `src/lib/components/Player/QueueHeader.svelte`,
  `src/routes/playlists/+page.svelte` — add-to-playlist surfaces with no snapshot.
- `src-tauri/core/src/outbox.rs` — `snapshot_ids`, `check_conflicts`,
  `ConflictPlan`, `flush_inner`, `execute_mutation`, and the pin at `:1550`.
- `src-tauri/core/src/sync_engine.rs` — `sync_playlists`, per-playlist fetch,
  failed fetches skipped.
- `src-tauri/core/src/queries/playlists.rs::replace_playlist_snapshot`,
  `src-tauri/core/src/queries/tracks.rs` — smart-refresh write.
- `docs/adr/0004-durable-offline-outbox.md` — the conflict heuristic and the
  local-DB rejection.
