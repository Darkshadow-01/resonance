    # 11 — Sync N+1 elimination, batching, resume

    Type: task
    Status: resolved
    Priority: P1
    Owner: engineering-database-optimizer, specialized-workflow-architect
    Blocked by: -

    ## Problem

    `sync_tracks` enumerates every album calling `get_album` once each (`sync_engine.rs:1003`), `ALBUM_FETCH_SPACING = 50ms` caps at 20 rps (10k albums = 500s gate delay), all details accumulate in memory, one transaction holds the write mutex for the whole library.

    ## Files to change

    `src-tauri/src/sync_engine.rs`, `src-tauri/src/commands/sync.rs`, `src-tauri/src/subsonic_client.rs` (batch APIs), `src/lib/services/sync.ts`, progress UI

    ## Implementation approach

    Use `getAlbumList2`-style bulk listing for detail hydration where API supports; bounded concurrency 4–8 in-flight; keep gate only as a floor. Stream album details into DB in 500-album batch commits. Add cancellation token (exists), retry with backoff, partial-failure recovery, per-album progress persisted in `sync_state` for resume. Progress event: albums processed/total/phase/elapsed/ETA.

    ## Acceptance criteria

    - no per-album sequential loop with 50ms sleep
- bounded concurrency 4-8
- batch commits (500)
- kill mid-sync → resume continues
- progress shows processed/total/phase/elapsed/ETA

    ## Tests required

    Existing tests: `sync_all_bounds_album_fetch_concurrency` etc. New: batch-commit test, resume test (interrupt then continue), cancellation test, partial-failure keeps prior data, progress payload shape test. Large-library fixture (2k albums) timing sanity.

    ## CI gate

    cargo test + vitest

    ## Evidence required

    test names; throughput numbers before/after on fixture
