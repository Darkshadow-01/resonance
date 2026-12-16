    # 34 — Discovery command surfaces

    Type: task
    Status: resolved
    Priority: P2
    Owner: engineering-software-architect, product-manager
    Blocked by: 25

    ## Problem

    `getSimilarSongs2`, `getSimilarSongs`, `getRandomSongs`, `getTopSongs`, `getNowPlaying` implemented backend-side but never surfaced (prior P1-8); local Fisher–Yates stand-in only.

    ## Files to change

    existing `src/lib/services/discovery.ts`, routes/components for: similar songs on track/album menus, top songs, random, now-playing, similar artists

    ## Implementation approach

    Wire UI: 'More like this' on album/track, Top songs shelf, 'Shuffle something' action, Now playing (who's listening), similar artists if parseable. Server-backed when capability present; local fallback clearly labelled. Never fake server data locally.

    ## Acceptance criteria

    - all five surfaced
- server vs local labelled
- graceful degradation

    ## Tests required

    Service tests already exist; add UI tests per surface incl. capability-off fallback label.

    ## CI gate

    vitest

    ## Evidence required

    test names
