    # 37 — Legacy getLyrics fallback

    Type: task
    Status: resolved
    Priority: P2
    Owner: engineering-software-architect
    Blocked by: 04

    ## Problem

    Only OpenSubsonic getLyrics2 path; legacy servers get nothing and feature silently absent.

    ## Files to change

    `src-tauri/src/subsonic_client.rs`, lyrics UI

    ## Implementation approach

    Try getLyrics2, fall back to legacy `getLyrics` on unsupported/version error. Show explicit 'Lyrics unavailable for this track' state.

    ## Acceptance criteria

    - legacy servers return lyrics
- clear unavailable state

    ## Tests required

    Rust fallback test (2 → legacy); UI unavailable state test.

    ## CI gate

    cargo test + vitest

    ## Evidence required

    test names
