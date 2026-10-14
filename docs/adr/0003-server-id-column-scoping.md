# ADR-0003: Scope local DB rows with a `server_id` column

## Status

Accepted

## Context

Resonance supports multiple saved servers (switch/logout without reinstalling). All local state — library, playlists, queue, scrobble backlog, downloads, sync markers — lived in one SQLite database keyed only by server-issued entity IDs. Server IDs are not globally unique (servers commonly hash file paths or use sequential ids), so two configured servers can collide on `albums.id = "1"` and silently mix libraries, stars, queue contents, and scrobbles.

Options considered:

1. **One database file per server** — clean isolation, but `init_db` runs before any auth is known, the active server can change at runtime, and every connection/readers pair would need swapping on switch.
2. **Prefixed keys / key-only scoping** — avoids PK rebuilds but pushes scoping into every SQL string by hand with no DB-level guarantee, and `sync_state`-style tables need a different scheme than entity tables.
3. **`server_id` column + composite PKs** — scoping enforced by the schema; queries filter on `server_id = active`.

## Decision

Choose (3):

- `server_id TEXT NOT NULL DEFAULT ''` on every row-scoped table; PKs become `(server_id, id)` (tables rebuilt in one transaction, `PRAGMA foreign_keys=OFF` outside it; `playlist_tracks`/`queue_state`/`scrobble_queue` are ALTERed).
- All queries filter on the active server id held in `DbState` (default `''` pre-auth = matches nothing).
- Active id = `serverUrl` with one trailing slash stripped + `::` + `username`, lowercased — identical formula in Rust (`AuthConfig::server_id`) and TS (`makeServerId`).
- FTS5 tables gain a `server_id UNINDEXED` column; triggers and searches are server-scoped.
- Legacy rows start as `server_id = ''` and are adopted by the first server activated after upgrade (`backfill_legacy_server_id`, deferred-FK transaction).
- Downloads live under `downloads/<hash(server_id)>/`; cover cache deliberately stays shared (art collisions are cosmetic and self-healing).

## Consequences

- (+) Cross-server ID collisions cannot mix data; scoping is schema-enforced, not convention.
- (+) Single-server upgrades keep their data (backfill).
- (-) Migration rebuilds the largest tables once at first open after upgrade (acceptable at current library sizes).
- (-) Every new query must thread the active server id — forgetting it returns no rows (fail-closed, not fail-open).
- (-) Rows written before the first post-upgrade auth are claimed by whichever server activates first; switching order matters only for users who already ran multiple servers pre-upgrade (documented limitation).
- (-) Cover art and storage usage/eviction stay global across servers (deliberate).
