    # 25 — Now Playing + Queue as routes

    Type: task
    Status: resolved
    Priority: P1
    Owner: engineering-frontend-developer, specialized-workflow-architect
    Blocked by: -

    ## Problem

    FullPlayer mounted as dialog in `+layout.svelte`; Queue inside CommandPalette; Android/desktop Back exits app; neither deep-linkable.

    ## Files to change

    `src/routes/+layout.svelte`, new `src/routes/now-playing/+page.svelte`, `src/routes/queue/+page.svelte`, router/navigation utils, FullPlayer/Queue components

    ## Implementation approach

    Create both routes backed by existing components. Back closes player overlay when open instead of exiting (history-aware). Preserve mini→full continuity, shared-element/view-transition where supported (`view-transition` CSS), focus restoration, deep links. Keep dialog path for the sheet gesture but route-anchored.

    ## Acceptance criteria

    - /now-playing and /queue deep-linkable
- Back closes player not app
- focus restored on close
- mini→full continuity preserved

    ## Tests required

    Route tests (navigation service), Back behavior unit, focus restoration test, Playwright deep-link + back test.

    ## CI gate

    vitest + playwright

    ## Evidence required

    test names; e2e back-trace
