    # 15 — Downloads: resume, TTL, cap, parallel, throttle, UI

    Type: task
    Status: resolved
    Priority: P1
    Owner: engineering-database-optimizer, engineering-frontend-developer
    Blocked by: 07

    ## Problem

    No resume; no TTL; 5GB cap hardcoded; `set_max_cache_size` has no caller; album downloads sequential; progress emits per chunk; listener only on downloads page; rows show raw trackId.

    ## Files to change

    `src-tauri/src/download_manager.rs`, `commands/download.rs`, `src/lib/stores/downloads.svelte.ts`, `src/routes/downloads/+page.svelte`, settings route, global listener in `+layout.svelte`

    ## Implementation approach

    HTTP Range resume where server supports (fallback restart); configurable cap via Settings wiring `set_max_cache_size`; TTL cleanup (age-based, user-configurable) + manual clear; parallel album downloads (bound 2–3); progress throttled to ~10Hz (batch events); global progress listener mounted in layout; download rows show artwork/title/artist/progress.

    ## Acceptance criteria

    - resume continues partial file
- cap configurable in Settings
- TTL enforced
- ≥2 parallel album downloads
- ≤10Hz progress events
- rows show art/title/artist

    ## Tests required

    Rust: resume with Range header mocked; TTL eviction; cap enforcement; concurrency bound. Frontend: row rendering test; throttling test (fake timers).

    ## CI gate

    cargo test + vitest

    ## Evidence required

    test names
