    # 32 — Command palette QA + shortcut help

    Type: task
    Status: resolved
    Priority: P1
    Owner: engineering-frontend-developer
    Blocked by: 25

    ## Problem

    Component exists in working tree (CommandPalette/*) but brief says docs-without-component and README advertises nonexistent `g→q`; no `?` overlay documented.

    ## Files to change

    `src/lib/components/CommandPalette/*`, `src/lib/stores/commandPalette.svelte.ts`, keyboard shortcuts, README.md, `?` overlay component

    ## Implementation approach

    Verify palette: Ctrl/Cmd+K binding, fuzzy matching, focus trap, Escape, only-implemented commands, navigation/playback/queue/search/sync/settings actions. Add `?` shortcut overlay. Fix README: implement `g→q` or remove claim.

    ## Acceptance criteria

    - Ctrl/Cmd+K opens palette
- `?` overlay lists real shortcuts
- README shortcuts all exist

    ## Tests required

    Existing palette tests + new: binding, escape, command list matches implemented set; overlay test; README claim scan.

    ## CI gate

    vitest

    ## Evidence required

    test names; README diff
