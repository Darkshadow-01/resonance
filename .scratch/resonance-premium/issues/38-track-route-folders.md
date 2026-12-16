    # 38 — Track route + music folder support

    Type: task
    Status: resolved
    Priority: P2
    Owner: engineering-software-architect
    Blocked by: 12

    ## Problem

    `getSong` unwired; no `/track/[id]` route; `musicFolderId` unsupported despite multi-library servers.

    ## Files to change

    new route `src/routes/track/[id]`, commands, subsonic client params, settings/library selector

    ## Implementation approach

    Wire getSong; track deep-link route (play/queue/copy). musicFolderId param plumbed to sync + browse with folder picker when server exposes multiple.

    ## Acceptance criteria

    - /track/:id works
- folder selector visible for multi-library
- sync scoped to selected folder

    ## Tests required

    Route test; folder param tests; single-library UI hides selector.

    ## CI gate

    cargo test + vitest + playwright

    ## Evidence required

    test names
