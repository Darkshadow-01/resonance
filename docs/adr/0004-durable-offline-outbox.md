# ADR-0004: Durable offline outbox for star and playlist mutations

## Status

Accepted

## Context

Offline mutations (star toggles, playlist create/rename/delete/add/remove/reorder) were
held in two in-memory frontend queues. Consequences observed in the code:

- Queues vanish on app restart, webview reload, or crash — the optimistic UI state and
  the queued intent diverge silently; the user believes the change is "pending" but it
  never replays.
- Flush lifecycle logic lived in Svelte components (`settings/+page.svelte`,
  `+layout.svelte`) with ad-hoc triggers, duplicating the scrobble backlog pattern
  (which already persists in SQLite).
- Playlist conflict detection compared the load-time snapshot against the **local**
  database (`get_playlist_tracks` command), which cannot observe changes made by other
  clients against the server.

Options considered:

1. **Keep in-memory queues, add localStorage persistence** — survives restart, but
   persistence stays in the frontend (no transactional coupling with the optimistic
   local library writes, JSON blobs unqueryable, no per-server scoping guarantee).
2. **Durable outbox table in the existing SQLite database** — same store as the
   optimistic local changes, `server_id` scoping enforced by the schema (ADR-0003),
   flush driven by existing Tauri commands, no new thread/worker.
3. **Background worker thread flushing on a timer** — adds concurrency (lock ordering,
   cancellation, duplicate flushes) for no observed need; triggers already exist
   (start, switch, network regain, visibility).

## Decision

Choose (2): a single `offline_mutations` table plus Rust-owned enqueue/flush/clear
commands.

- Schema: `id` PK, `server_id`, `entity_type`, `entity_id`, `op_type`, `payload`
  (compact JSON), `created_at`, `attempt_count`, `last_attempt_at`, `last_error`;
  index `(server_id, created_at)`.
- **Enqueue = one transaction**: apply the optimistic local change _and_ insert the
  outbox row, commit together — restart can never show a local change without its
  replay intent (or vice versa).
- **Flush runs on the active server only** (auth is per-active-server): app start/login,
  server switch, `online` event, tab visibility. Frontend dedups concurrent flushes via
  a shared in-flight promise; no worker thread.
- Replay order: FIFO by `created_at` within the active server.
- Error classification (evidence-based, one rule): `AppError::Network` messages built
  by `check_status` (`"<action> failed: <subsonic msg>"`) are **permanent** — the server
  refused the request (playlist deleted, permission denied) → log + delete. Everything
  else is **transient** → increment `attempt_count`, record `last_error`, back off.
- Backoff/budget: attempts 0–2 → 30 s, 3–5 → 5 min, beyond `MAX_ATTEMPT = 5` →
  dead-letter (row deleted at load time).
- **Playlist conflict heuristic preserved** (snapshot-based, no version/etag available
  in Subsonic): frontend attaches `baseTrackIds` (last confirmed server state) to
  playlist payloads at enqueue; flush probes `get_playlist` on the **server** before
  executing rows. Probe mismatch or permanent probe error → drop all rows for that
  playlist + surface "Playlist changed on server"; transient probe error → abort flush,
  keep rows.
- Star failures stay silent (drop after budget, `getStarred2` reconciles).
- Clearing: `server_id = outgoing` deleted on server switch, sign-out, active-server
  removal, and Delete All Data (`wipe_all_data` includes the table).
- No credentials in payloads (ids, names, track ids, indexes only); no telemetry.

Deviations from the original proposal, deliberate:

- `enqueue_mutation` derives `server_id` server-side from the active auth (frontend
  must not cross-write another server's rows).
- `flush_pending_mutations` takes an optional `server_id` used only for a sanity check;
  mismatched values are ignored with a warning (flush always targets active).

## Consequences

- (+) Queued mutations survive restart, crash, and webview reload; optimistic UI and
  replay intent stay consistent via the transactional enqueue.
- (+) One scoping mechanism (`server_id`, ADR-0003) covers offline backlog like every
  other local row; logout/switch/wipe cannot leak one server's queued ops into another.
- (+) Conflict detection finally observes the server, not the local cache.
- (+) No new dependencies, threads, or command patterns — reuses `DbState`, `AppError`,
  `params!`, toast conventions.
- (-) Flush holds the DB lock only across post-await bookkeeping (computed lock-free
  first), but concurrent flushes are still serialized through the single connection
  mutex — fine at current volume, revisit if outbox grows large.
- (-) Multi-element payloads replay wholesale; a partial server-side application of one
  batched row would re-apply on retry (current UI only enqueues single-element ops —
  documented `ponytail:` ceiling).
- (-) Removal of a _non-active_ server leaves its already-queued rows until wipe
  (consistent with existing library-row retention for removed servers).
