    # 20 — format=raw vs maxBitRate

    Type: task
    Status: resolved
    Priority: P1
    Owner: engineering-software-architect
    Blocked by: 01

    ## Problem

    `player.svelte.ts:85-86` sets `maxBitRate` then hardcodes `format=raw` — `raw` disables transcoding so bitrate cap likely ignored; documented behavior false.

    ## Files to change

    `src/lib/stores/player.svelte.ts` (applyBitrate), docs

    ## Implementation approach

    Verify against Subsonic spec: `format=raw` forces original. Make mutually exclusive: if maxBitRate > 0, omit `format=raw`; else keep raw. If live-server verification unavailable, write reproducible procedure and mark verified/unverified honestly in docs.

    ## Acceptance criteria

    - params mutually exclusive
- bitrate setting does what docs say
- verification status documented

    ## Tests required

    Unit: URL param matrix (bitrate 0 → format=raw, bitrate>0 → no format=raw). Procedure doc committed.

    ## CI gate

    vitest + docs

    ## Evidence required

    test names; verification procedure + status
