    # 16 — Search: ranking, paging, year column

    Type: task
    Status: resolved
    Priority: P1
    Owner: engineering-database-optimizer
    Blocked by: 12

    ## Problem

    FTS5 prefix-only; results capped 10/10/20; no paging; no year column despite TRD.

    ## Files to change

    `src-tauri/src/queries/search.rs`, `commands/search.rs`, `src/routes/search/+page.svelte`, `src/lib/services/queries.ts`

    ## Implementation approach

    Add keyset/offset paging per section with explicit `load more`; improve ranking (bm25 weighting across columns, phrase + prefix hybrid via `prefix` token filter or trigram fallback for short queries); add year to result rows; raise caps with paging instead of one-shot caps.

    ## Acceptance criteria

    - paging works per section
- year shown
- ranking improved with tests
- local-first latency preserved

    ## Tests required

    Rust: FTS paging tests (no dupes across pages), ranking fixture test, year column. Frontend: load-more test.

    ## CI gate

    cargo test + vitest

    ## Evidence required

    test names
