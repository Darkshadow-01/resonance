    # 30 — Virtualize large lists

    Type: task
    Status: resolved
    Priority: P1
    Owner: engineering-frontend-developer
    Blocked by: 25

    ## Problem

    `VirtualList` used only once (playlist route); Home Albums/Artists, search results, downloads, album/artist track lists unvirtualized — large libraries freeze DOM.

    ## Files to change

    routes: home, search, downloads, album, artist, favorites + `VirtualList.svelte`

    ## Implementation approach

    Adopt VirtualList for: Home Albums, Home Artists, Favorites, Search results, Downloads, Album tracks, Artist tracks. Preserve keyboard nav, selection, context actions, scroll restoration, a11y (proper roles on virtual rows). Don't virtualize short lists.

    ## Acceptance criteria

    - 7 lists virtualized
- keyboard/selection/context preserved
- scroll restoration works

    ## Tests required

    Component tests: row count bounded for large fixture; keyboard nav works over virtual window; scroll restore test.

    ## CI gate

    vitest + playwright

    ## Evidence required

    test names
