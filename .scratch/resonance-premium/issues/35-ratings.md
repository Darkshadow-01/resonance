    # 35 — Five-star ratings

    Type: task
    Status: resolved
    Priority: P2
    Owner: engineering-frontend-developer
    Blocked by: 12

    ## Problem

    `setRating` unimplemented in UI.

    ## Files to change

    commands (rating), TrackRow/album UI, outbox extension

    ## Implementation approach

    Five-star control with optimistic update + offline outbox (star.rs pattern). Capability detection; degrade to hidden when unsupported.

    ## Acceptance criteria

    - rating UI sends setRating
- optimistic + offline queue
- graceful when unsupported

    ## Tests required

    Outbox test, optimistic test, unsupported-server test.

    ## CI gate

    cargo test + vitest

    ## Evidence required

    test names
