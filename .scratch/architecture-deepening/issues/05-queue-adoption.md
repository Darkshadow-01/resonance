# 05 — Move the queue adoption rule next to Player

Status: done
Type: task
Blocked by: 03 (queue shims)

## Goal

The choice between the server's play queue and the local `queue_state` row becomes a core rule.
The webview keeps the I/O (load both, resolve stream URLs, apply the chosen queue) but no longer
decides which source wins or which index/position to resume.

Same PR: the `CONTEXT.md` fix if ticket 03 did not land it.

## Current state (verified)

`src/lib/stores/player.svelte.ts`:

- `persistQueue` (2069–2097) and `persistServerQueue` (2099–2113).
- `restoreQueue` (2115–2173): loads local state, loads the server play queue; **if the server has
  tracks, the server wins**, with the local `shuffle`/`repeat_mode` because Subsonic stores
  neither, the server's index (default 0) and `position_ms`; then it persists the adopted queue
  locally and returns.
- Local fallback: prune stale rows, then restore with the locally saved position.
- `restoreTracks` (2175–2233) resolves each track's stream source, drops unresolved tracks,
  calls `qm.restore`, and applies the resume position only when the track matches and the
  position is not within 2 s of the end.

Core:

- Queue rules: `core/src/queue.rs:149–510`.
- Player: `core/src/player.rs` (`play_current` 230–310). This is where the rule belongs.
- Persisted DTO: `core/src/db.rs:2381` (`QueuedTrackDto`).
- Server queue command: `src-tauri/src/commands/play_queue.rs:26–78`.

## Design

In `core/src/player.rs` (or `core/src/queue.rs` if it reads better with the DTOs; decision says
next to Player):

```rust
pub enum QueueSource { Server, Local }

pub struct PersistedQueue {
    pub tracks: Vec<QueuedTrackDto>,
    pub index: i64,
    pub shuffle: bool,
    pub repeat: RepeatMode,
}

pub struct ServerQueue {
    pub tracks: Vec<QueuedTrackDto>,
    pub index: Option<i64>,
    pub position_ms: i64,
}

pub struct AdoptedQueue {
    pub source: QueueSource,
    pub tracks: Vec<QueuedTrackDto>,
    pub index: i64,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    /// Server position only; the local saved-position store stays in the shell.
    pub resume_seconds: Option<f64>,
    pub resume_track_id: Option<String>,
}

/// `None` when neither source has tracks.
pub fn adopt_queue_state(
    local: Option<PersistedQueue>,
    server: Option<ServerQueue>,
) -> Option<AdoptedQueue>;
```

The rule, ported exactly:

1. Server wins when `server.tracks` is non-empty.
2. Index = `server.index.unwrap_or(0)`; the core clamps a negative/out-of-range index when the
   queue is restored.
3. `shuffle`/`repeat` come from the local row when present, defaults otherwise.
4. Resume = `position_ms / 1000` when positive; resume track = the server track at that index.
5. Otherwise the local row, with `resume_seconds: None` (the shell's saved-position store is
   unchanged).
6. Empty both sides → `None`.

Tauri: add `queue_adopt` next to the other queue commands (`commands/queue.rs`), taking both
DTOs and returning `Option<AdoptedQueue>`. No I/O in the command; the webview still loads both
states as today, so the change is one extra IPC after two existing ones and no new failure mode.

Webview: `restoreQueue` keeps both loads and the prune step, replaces the inline branch with the
`queue_adopt` call, and feeds `restoreTracks` from `AdoptedQueue`. `restoreTracks` keeps URL
resolution and the 2-second end-of-track guard (that guard is player behaviour, not adoption).

## Tests

- Rust unit tests in `player.rs` / `queue.rs`, ported from the TS `restoreQueue` cases
  (`player.test.ts:1197–1406`):
  - server wins over local, including index and `position_ms`;
  - local `shuffle`/`repeat` override the server's absent values;
  - server index missing → 0; out-of-range → clamped by the queue;
  - local fallback when the server is empty;
  - both empty → `None`;
  - `position_ms` 0 → no resume; negative → no resume.
- The existing TS `restoreQueue` tests stay unchanged; they are the integration evidence.
- `npm run test` and the queue e2e specs pass.

## Docs

- `CONTEXT.md`: if ticket 03 already replaced `QueueManager` with **Queue** and **QueueClient**,
  add one sentence to **QueueClient**: "Restoring a queue is a core decision: the client passes
  the local and server states to `queue_adopt` and renders the result." Do not reintroduce the
  removed class name.

## Out of scope

- Moving `persistQueue`/`persistServerQueue` or the saved-position store into the core.
- Changing which source wins, or the 2-second resume guard.
- Persisting `shuffle`/`repeat` to the server (Subsonic cannot).

## Definition of done

- `restoreQueue` contains no `if (server && ...)` choice.
- The adoption cases exist once, in Rust, and the TS tests pass against them.
- No change to `savePlayQueue`/`getPlayQueue` payloads.

## Risks

- `QueuedTrackDto` has no `url`; do not add one to move the rule. Resolution stays in the shell.
- The local path's `pruneStaleQueueState` must still run before adoption; moving it would change
  behaviour.

## Implementation amendments (found during implementation)

- **The rule landed in `core/src/player.rs`**, not `queue.rs`. It decides what the player restores,
  and it needs the persisted/server DTOs; the queue only clamps the index it is handed. Public
  types: `QueueSource`, `PersistedQueue`, `ServerQueue`, `AdoptedQueue`, `adopt_queue_state`.
- **`repeat_mode` is mapped to `repeat` at the call site.** `queue_adopt(local, server)` takes the
  ticket's shapes; the webview turns `QueueState.repeat_mode` into `PersistedQueue.repeat` in one
  line. No `savePlayQueue`/`getPlayQueue` payload changed.
- **Prune ordering deviation.** `pruneStaleQueueState` now runs whenever a local row exists, before
  the `queue_adopt` call, so the core is handed the pruned row. This means a server-wins restore
  also prunes (then `persistQueue` overwrites the local row anyway). New edge: a prune failure now
  aborts a server restore, where previously it only affected the local path. Existing fatal error
  handling was kept (ruling 1); final state is unchanged when prune succeeds.
- **Resolution fallback preserved (ruling 2).** If a server adoption's tracks all fail
  `resolveSource`, the shell calls `adopt_queue_state(local, None)` once and tries the local row,
  as the old inline branch did. No existing TS `restoreQueue` case covers this path (the server
  cases all resolve), so it is noted here and in the PR body rather than given a new TS test.
- **TS test wiring only (ruling 3).** Three `restoreQueue` cases gained a `queue_adopt` answer in
  their `invoke` mocks (`restores valid queue`, `prefers the server play queue`, `prunes stale
  tracks`). No assertion or test name changed.
- **The browser shim needs its own port** because it has no Rust and keeps a live
  `serverPlayQueue`: `src/lib/services/queueAdoption.ts`, documented as the authoritative rule's
  clone and kept runtime-portable. The e2e shim answers `queue_adopt: () => null`; that is accurate
  only because its `load_queue_state` and `get_server_play_queue` are always null (comment says so).
- **Conformance fixture (ruling 4).** `test-vectors/queue-adoption.json` has 11 exact cases; run by
  `src-tauri/core/tests/queue_adoption_conformance.rs` and
  `src/lib/services/__tests__/queueAdoption.conformance.test.ts`. The ten Rust unit tests remain.
- **E2E:** `player-interaction` and `reorder-batch` pass (14/14). `authenticated-screens` still has
  exactly the four pre-existing failures (missing `get_library_decades` / `get_local_discovery`
  handlers and the pageerror); `queue_adopt` is not among the unmatched commands. See
  `.scratch/e2e-fixture-gaps/issues/01-authenticated-screens-missing-handlers.md`.
- Gates: `npm run test` 132 files / 1786 tests; core 10 binaries; shell tests; clippy; prettier;
  shell-free script all clean.
