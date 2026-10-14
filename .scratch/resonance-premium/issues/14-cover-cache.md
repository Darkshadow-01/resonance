    # 14 — Cover cache LRU without scans

    Type: task
    Status: resolved
    Priority: P1
    Owner: engineering-database-optimizer
    Blocked by: -

    ## Problem

    LRU eviction scans full directory; LRU touch opens file on every hit; both synchronous inside async fns.

    ## Files to change

    `src-tauri/src/cover_cache.rs` (+ tests)

    ## Implementation approach

    In-memory LRU index (HashMap + linked list or `lru` crate if already in tree — else hand-rolled) hydrated once at startup from directory listing, updated on hit/miss. Eviction by index, no rescan. Persist size accounting in memory. Keep traversal guards + 0600 perms.

    ## Acceptance criteria

    - O(1) hit path, no file open on hit
- eviction without directory scan
- limits and traversal guards preserved

    ## Tests required

    Rust tests: hit/miss/evict order, size cap respected, traversal id rejected, permissions.

    ## CI gate

    cargo test

    ## Evidence required

    test names
