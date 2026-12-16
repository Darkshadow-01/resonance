# Architecture deepening — spec

Status: decisions settled (2026-12-11). **Design-only: no implementation in this phase.**
Tracked in `.scratch/architecture-deepening/issues/`.

## Why

Five seams came out of the architecture review. Each one either duplicates a rule across
languages or leaves domain behaviour in an adapter; each fix is a deepening, not a rewrite.

| # | Change | Where the friction is |
| - | ------ | --------------------- |
| 01 | Outbox into the core | 670 Tauri-free lines and 32 tests live in `commands/offline_outbox.rs` |
| 02 | Reorder controller | the stateful drag machine is copied into two pages and behaves differently |
| 03 | Queue shims | two test/browser shims reimplement `core::Queue` and have drifted |
| 04 | Facets | the same filter question has three implementations with different inheritance |
| 05 | Queue adoption rule | the server-vs-local choice lives in the webview, untestable from Rust |
| 06 | Stream protocol split | `stream_protocol.rs` holds a protocol adapter and an image proxy |
| 07 | No-snapshot conflict gap | follow-up only, recorded here so it is not lost |

## Settled decisions

1. **Outbox**: move the local write helpers from `commands/playlists.rs` (`local_rename_playlist`,
   `local_delete_playlist`, `local_add_track`, `local_remove_track`, `local_reorder_playlist`,
   `local_track_count`) into the outbox module so the core owns the whole transaction. No
   callbacks into the shell.
2. **Outbox move is behaviour-preserving.** The 32 existing tests stay unchanged. The
   no-snapshot conflict gap is a separate follow-up ticket (07) with its own test.
3. **Queue, step 1 (ticket 03)**: shims only — one shared pure TypeScript queue implementation
   plus a conformance fixture.
4. **Queue, step 2 (ticket 05, separate PR)**: move the webview's server-adoption rule next to
   `Player` in the core.
5. **Shim honesty**: the shared implementation is called by the browser shim and the tests; a
   conformance fixture must pass in **both** Rust and TypeScript. No shim generation from Rust,
   no real-Tauri e2e yet. The browser demo still needs the shim.
6. **Reorder**: the controller owns selection, drag and announcement; the write strategy stays
   behind an `apply(order)` adapter. Queue keeps N sequential `moveTrack` calls; playlist keeps
   one atomic `reorderPlaylist`. The partial-failure difference is intentional.
7. **Facets**: delete `hasBackendFacets` (always true) and `evaluateSmartFilter`. Enforce the
   remaining SQL/shim agreement with a cross-language conformance fixture. No shared runtime
   predicate — it cannot compile to SQL.
8. **Sniff table**: one magic-byte table, `core::cover_cache::sniff_image_mime(bytes) ->
   Option<&str>`. The existing JPEG-defaulting caller supplies the fallback; the image proxy
   keeps strict `None` as a caller.
9. **Glossary**: in the queue PR, replace the stale `QueueManager` entry with **Queue** and
   **QueueClient**, and fix the "held in memory by the player" sentence.

## Order

`01 outbox → 02 reorder → 03 queue shims → 04 facets → 05 queue adoption → 06 stream split`

Tickets 03 and 04 both touch the shims and must stay adjacent. 05 is the queue's second PR and
deliberately follows the shim work. 06 is independent. 07 is not implemented in this phase.

One PR per ticket. No ticket bundles a behavioural change with a refactor or a test-infrastructure
change.

## Cross-cutting rules

- **Conformance fixtures live in `test-vectors/`** and are read by both suites. A behaviour that
  exists on both sides of the language seam gets one fixture, two runners.
- **The e2e shim is injected as a classic script** (`tauriShimMain.toString()`), so any shared
  module it uses must be import-free and self-contained. The fixture prepends its source.
- **No new dependencies.** No WASM, no code generation, no real-Tauri e2e in this phase.
- **No behavioural change** except where a ticket explicitly deletes dead code (04). If a test
  would change meaning, stop and split the PR.

## Verification for every PR

- `npm run test`
- `cargo test --workspace` (or the two crates touched)
- `cargo clippy --workspace --all-targets`
- `npx prettier --check .`
- the existing e2e suite for the surface touched
- test count: no test lost; a deleted test must be named in the PR body with the reason

## Out of scope

- The no-snapshot conflict gap (ticket 07).
- Replacing the shims with the real core or a WASM build.
- Splitting `player.svelte.ts` wholesale; ADR-0011 defers that to ticket 3a-4.
- Any change to `is_permanent`/backoff semantics, queue ordering, or facet results.
