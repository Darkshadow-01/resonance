    # 17 — Local play counts and history

    Type: task
    Status: resolved
    Priority: P1
    Owner: engineering-software-architect, engineering-frontend-developer
    Blocked by: 13

    ## Problem

    Tracks have no `play_count`/`last_played`; Recently Played is server-only and vanishes offline.

    ## Files to change

    `src-tauri/src/db.rs` (columns + migration), player scrobble path, `queries/tracks.rs`, recently-played UI

    ## Implementation approach

    Add `play_count INTEGER`, `last_played_at TEXT` to tracks. Increment on successful playback start (>= threshold seconds). Recently Played reads local table first (works offline); reconcile with server `getNowPlaying`/topSongs where available.

    ## Acceptance criteria

    - columns exist + migrated
- plays recorded locally
- Recently Played works offline
- reconciliation defined

    ## Tests required

    Migration test; increment test; offline recently-played test; server reconcile merge test.

    ## CI gate

    cargo test + vitest

    ## Evidence required

    test names
