    # 03 — Per-server queue isolation

    Type: task
    Status: resolved
    Priority: P0
    Owner: engineering-database-optimizer, engineering-software-architect
    Blocked by: -

    ## Problem

    `queue_state` uses `id INTEGER PRIMARY KEY CHECK (id = 1)` (`db.rs:128`), so saving server B's queue overwrites server A's. README/CHANGELOG claim per-server isolation that does not exist.

    ## Files to change

    `src-tauri/src/db.rs` (schema + migration), `src-tauri/src/commands/queue.rs`, `src/lib/services/queue_manager.ts`, README.md, CHANGELOG.md

    ## Implementation approach

    Migration: rebuild `queue_state` with `PRIMARY KEY (server_id)`, copying existing row to `server_id=''`→current active server mapping preserved. Remove `CHECK (id = 1)`. Audit every read/write for server_id binding.

    ## Acceptance criteria

    - saving B's queue leaves A's intact
- restore reads only active server's queue
- migration preserves existing queue
- docs claim matches behavior

    ## Tests required

    Migration test on fixture DB (old schema → new, data preserved). Cross-server test: save A, save B, restore A = original. Frontend queue_manager test with server switch.

    ## CI gate

    cargo test + vitest + migration job

    ## Evidence required

    test names; migration log; README/CHANGELOG diff
