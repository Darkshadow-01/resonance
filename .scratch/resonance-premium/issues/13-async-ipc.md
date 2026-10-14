    # 13 — Blocking commands → async

    Type: task
    Status: resolved
    Priority: P1
    Owner: engineering-software-architect
    Blocked by: 03

    ## Problem

    28 synchronous commands; `wipe_all_data`, `clear_cache`, `get_cover_cache_size`, `get_discover_picks`, queue commands block UI thread; queue restore can block behind sync write transaction.

    ## Files to change

    `src-tauri/src/commands/*.rs`, `src-tauri/src/lib.rs`, frontend invoke sites (type change sync→async)

    ## Implementation approach

    Convert blocking commands to `async fn` (they already run on the async runtime via spawn_blocking for SQLite where needed). Queue reads use reader connections (WAL) on a read-only pool. Ensure restore never waits on a writer transaction.

    ## Acceptance criteria

    - converted commands are async
- queue restore concurrent with sync write (test)
- no UI jank on wipe/clear/usage

    ## Tests required

    Rust: queue read succeeds while write transaction held open (two connections). Compile-time: invoke types updated; frontend tests for changed call sites.

    ## CI gate

    cargo test + vitest + svelte-check

    ## Evidence required

    test names; command classification table
