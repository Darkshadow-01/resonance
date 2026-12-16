    # 36 — Navidrome smart playlists

    Type: task
    Status: resolved
    Priority: P2
    Owner: engineering-software-architect
    Blocked by: 34

    ## Problem

    Smart playlists absent; must not fake locally.

    ## Files to change

    playlists queries/commands, playlists route

    ## Implementation approach

    Detect smart playlist type from server (Navidrome extension), list them distinctly, open/read-only, refresh, play. Unsupported servers: feature hidden.

    ## Acceptance criteria

    - smart playlists browsable/playable when supported
- hidden otherwise
- never faked

    ## Tests required

    Fixture tests with smart playlist payload; unsupported path hidden.

    ## CI gate

    cargo test + vitest

    ## Evidence required

    test names
