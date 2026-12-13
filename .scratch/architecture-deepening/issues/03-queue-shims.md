# 03 — One queue implementation for the shims

Status: done
Type: task
Blocked by: none

## Goal

The browser shim and the e2e shim call one pure TypeScript queue implementation instead of two
drifting reimplementations of `core::Queue`. A conformance fixture, read by both the Rust queue
tests and the TS module, pins the shared behaviour.

## Current state (verified)

- Canonical rules: `src-tauri/core/src/queue.rs:149–510`.
- Browser shim: `src/lib/tauri-web-shim.ts:619–645` (state + snapshot helpers) and `1680–1834`
  (command handlers).
- E2E shim: `tests/e2e/fixtures/shim.ts:58–121` (helpers) and `476–584` (handlers).
- Both shims apply `queue_play_track` as `tracks = [...tracks]` and **ignore the shuffle flag**
  (`tauri-web-shim.ts:1681–1688`, `tests/e2e/fixtures/shim.ts:482–490`), while
  `Queue::play_track` shuffles when shuffle is on (`core/src/queue.rs:266–281`).
- The e2e shim is injected as a classic script: `tauriShimMain.toString()` in
  `buildShimInitScript` (`tests/e2e/fixtures/shim.ts:1082`). It cannot `import`.

## Design

New `src/lib/services/demoQueue.ts`:

```ts
export interface QueueTrack {
  id: string; title: string; artist: string; duration: number;
  cover_art: string | null; starred: string | null;
}

export function createDemoQueue(initial: {
  tracks: QueueTrack[]; index: number | null;
  shuffle: boolean; repeat: 'off' | 'all' | 'one';
}): {
  snapshot(): QueueSnapshot;
  playTrack(track: QueueTrack, tracks: QueueTrack[]): QueueOutcome;
  next(): QueueOutcome;
  previous(): QueueOutcome;
  toggleShuffle(): QueueOutcome;
  toggleRepeat(): QueueOutcome;
  remove(index: number): QueueOutcome;
  add(track: QueueTrack): QueueOutcome;
  jumpTo(index: number): QueueOutcome;
  move(from: number, to: number): QueueOutcome;
  clear(): QueueOutcome;
  restore(tracks: QueueTrack[], index: number, shuffle: boolean, repeat: RepeatMode): QueueOutcome;
};
```

Constraints:

- **Import-free and self-contained.** No module-scope references, no imports. It is injected by
  `toString()`, like `tauriShimMain`; `.toString()` must produce valid standalone JS.
- Port the rule order from `core::Queue` exactly, including the two orderings ADR-0011 calls
  out: `toggleShuffle` reads the playing track **before** restoring the original order;
  `remove` compares against the raw cursor **after** the splice.
- The browser shim imports it normally. The e2e fixture prepends
  `(${createDemoQueue.toString()})` and assigns the instance to a global that
  `tauriShimMain` reads; add a test asserting the serialised source parses with `new Function`.

## Conformance fixture

New `test-vectors/queue-conformance.json`. Cases:

- `play_track` with shuffle on: assert the result is a permutation of the input, the played
  track is current, and `shuffle` is true (exact order is RNG-dependent, see risk).
- `play_track` with an unknown track: first track becomes current.
- empty queue: `current_index` null, `peek_next` null.
- `next` at the end with repeat off/all/one.
- `previous` at the first track.
- `remove` of the current track, of a track before it, and of the last one.
- `toggle_shuffle` on then off: the original order is restored and the same track stays current.
- `toggle_repeat` cycles off → all → one → off.
- `move`, `jump_to`, `add`, `clear`.

Each case has `initial`, `ops`, and either `expected` (exact snapshot) or
`expected_invariants` (`ids`, `current_id`, `shuffle`, `repeat`). Runs:

- Rust: `src-tauri/core/tests/queue_conformance.rs`, applying ops to `Queue::with_seed(7)` and
  comparing snapshots.
- TS: `src/lib/services/__tests__/demoQueue.conformance.test.ts`, applying ops to
  `createDemoQueue` and comparing.

Do not assert exact shuffled order: Rust's shuffle is seeded and the TS shim uses randomness.
The invariant form is what catches the drift (the old shim returns an unshuffled queue).

## Tests

- The conformance fixture in both languages.
- A test that `createDemoQueue.toString()` parses and contains no `import`.
- Existing shim tests and the queue/shuffle e2e specs pass unchanged.
- `src/lib/stores/queue_client.ts` needs no change: it already talks to `QueueApi`.

## Docs

- `CONTEXT.md`, in the same PR: replace the stale `QueueManager` entry with **Queue** and
  **QueueClient**, and fix the Queue sentence. Draft:

  > **Queue**: The ordered list of Tracks prepared for playback. The rules (playing order,
  > cursor, shuffle, repeat) are a value in `resonance-core` (`core/src/queue.rs`); a shell
  > holds the instance and the webview renders its snapshot. Persisted locally to the SQLite
  > `queue_state` table (debounced, per server) so it survives a restart; never sent to the
  > Subsonic server.
  > _Avoid_: Playlist (use Queue for playback, Playlist for persisted lists)

  > **QueueClient**: The webview's adapter over the shell's queue snapshot
  > (`src/lib/stores/queue_client.ts`). It asks the shell for every operation and keeps the
  > returned snapshot for rendering; it holds no rules. Its `QueueApi` is the seam tests
  > replace.
  > _Avoid_: QueueManager (removed), PlayerQueue

  Also change the `QueuedTrack` sentence "PlayerStore maps TrackRow → QueuedTrack before handing
  off to QueueManager. QueueManager never sees the full TrackRow." to name `QueueClient` and
  drop the reference to the removed class. Do not touch `url`: it is the webview's own field.

## Out of scope

- The server-adoption rule (ticket 05).
- Browser demo data.
- Replacing the shims with the real core or a WASM build.

## Definition of done

- Neither shim defines queue advance/retreat/shuffle rules of its own.
- The conformance fixture passes in Rust and TS.
- `CONTEXT.md` has no `QueueManager` entry and no stale "held in memory by the player" claim.

## Risks

- The e2e injection path is the fragile part. Prove it with the parse test before wiring the
  handlers.
- A port that copies only the happy path will miss `toggleShuffle`/`remove` ordering. Port the
  existing Rust unit cases into the fixture first, then make both runners pass.

## Implementation amendments (found during implementation)

- **The e2e shim consumes the factory through a global.** `buildShimInitScript` emits
  `window.__resonanceDemoQueue = (<createDemoQueue.toString()>)(...)` ahead of
  `tauriShimMain.toString()`, because a classic script cannot import. The browser shim imports the
  same module directly as `createDemoQueue`. One implementation, two consumption paths.
- **`next_random` is not ported.** Rust seeds its shuffle (`Queue::with_seed(7)`); TypeScript uses
  `Math.random()` Fisher–Yates. Shuffle fixture cases therefore assert invariants only —
  permutation, current track, `shuffle` flag — never exact order.
- **`remove` on the last remaining track keeps a raw cursor of 0.** It mirrors Rust's
  `len().saturating_sub(1)` instead of setting `null`, so a later `add` becomes current. Pinned by
  exact-expected fixture cases (`remove` of the last track, and remove-then-add).
- **Fixture scope.** 44 cases ported from the Rust unit cases plus the ticket gaps, run by
  `src-tauri/core/tests/queue_conformance.rs` (`Queue::with_seed(7)`) and
  `src/lib/services/__tests__/demoQueue.conformance.test.ts`. The 38 Rust unit tests stay.
- **Pre-existing e2e gaps, unchanged by this ticket.** `authenticated-screens.spec.ts` fails on
  `get_library_decades` / `get_local_discovery` missing from the e2e shim on `master` too; verified
  by stashing the shim diff. Queue specs (`player-interaction`, `reorder-batch`) pass unchanged.
