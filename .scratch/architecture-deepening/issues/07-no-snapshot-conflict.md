# 07 — No-snapshot playlist conflict gap (follow-up)

Status: decided
Type: task
Blocked by: 01

## Decision

Layers 1 and 2 adopted, layer 3 deferred. The full analysis and the
maintainer-confirmed decision are in
[`07-adoption-options-memo.md`](07-adoption-options-memo.md). The rename blind
spot found during that analysis is tracked separately in
[`08-rename-conflict-blind-spot.md`](08-rename-conflict-blind-spot.md).

Implementation of layers 1 and 2 is a separate ticket, to be planned later.

## The gap

A queued Playlist mutation carries a snapshot of the last known-good server order in its payload.
`check_conflicts` compares the server's current order against that snapshot and discards the row
when another client changed the playlist.

When no snapshot was captured, the row still queues and replays **best-effort** with no conflict
check (`src-tauri/src/commands/offline_outbox.rs:436–497`; the `continue` at 457 is the documented
ceiling). A snapshot exists only if the playlist page was opened this session and registered one
(`src/routes/playlist/[id]/+page.svelte:193` → `src/lib/services/offline-outbox.ts:34`, consumed
by `src/lib/services/playlist-op-queue.ts:100`).

So: queue a playlist change while offline without opening the playlist, another client edits the
same playlist, reconnect → the queued change can overwrite their edit.

This is **not** a restart problem: the snapshot travels in the row and survives restart. It is a
capture problem.

## Required now (in this phase)

- Record the gap here.
- Add a pinning test once ticket 01 lands: in the core outbox tests, enqueue a playlist op with
  no snapshot, have the mock server return a different playlist, flush, and assert the op is
  applied (current behaviour). The test exists so a future fix cannot change the behaviour
  silently.

## Options considered

1. **Persist a last-known server snapshot per playlist on every successful load and sync**, not
   only when the page is open. The map is then rarely empty; conflict checks keep working
   offline. Smallest behavioural change, but still not universal.
2. **Fetch the server playlist at enqueue** when online. Does not help the offline case, which is
   the one that matters.
3. **Use the local DB as the baseline** when no snapshot exists. ADR-0004 rejects this: the local
   DB cannot observe changes made by other clients.
4. **Refuse to enqueue without a snapshot**, telling the user to open the playlist first. Loses
   offline capability for that op.
5. **Fetch at flush and re-apply idempotently** (add-if-absent, rename only if the server name
   still matches the pre-image). Needs a baseline for rename/remove; does not solve them alone.

The decision is recorded in the memo linked above; do not bundle it with ticket 01.

## Definition of done (for this ticket)

- A decision is recorded (an option chosen or explicitly deferred), and the pinning test from
  "Required now" exists.
- No behaviour changes without that decision.
