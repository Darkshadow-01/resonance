    # 09 — Persistent rate limiter with backoff

    Type: task
    Status: resolved
    Priority: P0
    Owner: security-appsec-engineer
    Blocked by: 12

    ## Problem

    Rate limiter (`commands/rate_limit.rs`) is in-memory, resets on restart, applies only around `ping_server` (sync.rs:169), fixed 3-failure/30s lockout — weak and misleading.

    ## Files to change

    `src-tauri/src/commands/rate_limit.rs`, `src-tauri/src/db.rs` (table), `src-tauri/src/commands/sync.rs` + auth/other network commands

    ## Implementation approach

    Persist failure counters + lockout-until in SQLite keyed by `(server_id, username)`. Exponential backoff (e.g. 30s, 60s, 120s… cap 15min) with jitter-free simple progression. Apply to all authenticated Subsonic command entry points, not just ping. Document honestly: brute-force mitigation for a local client, not a security boundary.

    ## Acceptance criteria

    - survives process restart
- exponential backoff
- applied to auth + sync + search entry points
- docs state limits honestly

    ## Tests required

    Rust tests: failures persist across RateLimitState re-init (shared DB); backoff schedule unit test; per-key isolation (server A lockout doesn't lock B).

    ## CI gate

    cargo test

    ## Evidence required

    test names
