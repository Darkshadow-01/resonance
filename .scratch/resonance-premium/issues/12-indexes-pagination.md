    # 12 — Indexes + bounded genre/year queries

    Type: task
    Status: resolved
    Priority: P1
    Owner: engineering-database-optimizer
    Blocked by: -

    ## Problem

    Missing composite indexes `tracks(server_id, starred)`, `albums(server_id, starred)`, `artists(server_id, name NOCASE)`, `playlists(server_id, name NOCASE)`, `albums(server_id, genre, created)`, `albums(server_id, year, created)`; genre/year queries unbounded (`queries/albums.rs:302,363` from prior checklist); `playlist_tracks` lacks PK/unique.

    ## Files to change

    `src-tauri/src/db.rs`, `src-tauri/src/queries/albums.rs`, `tracks.rs`, `artists.rs`, `playlists.rs`

    ## Implementation approach

    Add the six composite indexes in a migration. Add keyset pagination (cursor = (created, id) or (name, id)) with LIMIT (default 100, cap 500) to genre/year/starred/browse queries. Add `playlist_tracks` PK `(playlist_id, track_id)`/unique position where integrity allows. Capture EXPLAIN QUERY PLAN before/after. Remove dead indexes only if proven unused via plan/log evidence.

    ## Acceptance criteria

    - all six indexes exist
- genre/year queries have LIMIT + keyset cursor
- query plans show index seek not scan
- playlist_tracks integrity constraints

    ## Tests required

    Rust: EXPLAIN QUERY PLAN assertions (scan→seek) in tests; pagination test (page boundaries, no dupes/skips); large-library fixture.

    ## CI gate

    cargo test

    ## Evidence required

    query plans before/after; test names
