# 08 — Rename conflict blind spot

Status: needs-triage
Type: task
Blocked by: none

## The gap

Playlist conflict detection compares **track ids only**. In
`core/src/outbox.rs::check_conflicts`, the server's current ids are compared with
the `baseTrackIds` snapshot carried in the queued row; a matching order means
"unchanged", so the row is replayed.

A concurrent rename by another client does not change the track order. The
snapshot still matches, so the queued rename is replayed and overwrites the other
client's name. This is undetectable even when a snapshot is present.

The payload makes it worse: `RenamePayload` in `core/src/outbox.rs` carries only
`name`. There is no pre-image of the server name to compare against, and
`playlist-op-queue.ts::applySnapshot` tracks no names.

This is independent of the no-snapshot capture gap in
[`07-no-snapshot-conflict.md`](07-no-snapshot-conflict.md): adopting layer 1 there
makes snapshots reliable, but the comparison still sees only track ids.

## Scope

Decide one of:

1. **Name pre-image in the payload.** Capture the last known server name wherever
   the snapshot is captured, carry it in `playlist_update` rows, and extend
   conflict detection to require the server name to still match before replaying.
2. **Server metadata.** Use a server-side version/etag if an OpenSubsonic
   extension provides one; otherwise document that there is no portable signal.

Either way, decide what happens on mismatch: discard the rename (consistent with
the track-mismatch rule) and surface the existing conflict toast.

## Why it can wait for a decision

The impact is bounded to the playlist name, not the track order. The destructive
cases (remove by index, reorder over a changed order) are the ones the 07 layers
target.

## Definition of done

- A decision is recorded (option chosen or explicitly deferred).
- Add a pinning test only if behaviour is intentionally left unchanged.
- No behaviour change without that decision.

## Out of scope

- Re-litigating the 07 layer decisions.
- Any change to track-id conflict detection.
