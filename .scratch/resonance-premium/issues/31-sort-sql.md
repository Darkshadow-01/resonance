    # 31 — SQL-backed sorting + filter UI

    Type: task
    Status: resolved
    Priority: P1
    Owner: engineering-database-optimizer, engineering-frontend-developer
    Blocked by: 12, 17

    ## Problem

    Client-side sorting re-runs on every append; Rust queries fixed ORDER BY, no sort params; no sort/filter UI (prior P1-4 `grep sortBy src` → 0).

    ## Files to change

    `src-tauri/src/queries/*.rs`, commands, `src/lib/services/sort.ts` (exists), sortPrefs (exists), list UIs

    ## Implementation approach

    Add `sort_by`/`sort_dir` params to list queries: title, artist, year, recently added, play count, genre. Validate against allowlist (SQL injection safe — map to fixed clauses). Filter UI on relevant surfaces. Persist per-view prefs via existing sortPrefs service.

    ## Acceptance criteria

    - SQL receives sort params (no client re-sort)
- allowlisted sorts only
- prefs persist per view

    ## Tests required

    Rust: sort param → SQL mapping tests incl. injection attempt rejected. Frontend: sort UI applies + persists.

    ## CI gate

    cargo test + vitest

    ## Evidence required

    test names
