    # 29 — Mobile/responsive correctness

    Type: task
    Status: resolved
    Priority: P0
    Owner: engineering-frontend-developer, engineering-desktop-app-engineer
    Blocked by: 25

    ## Problem

    `isMobile` computed once in `onMount` (`+layout.svelte:116`); crossing 768px keeps wrong shell/controller; no Settings in BottomNav; FullPlayer sheet has close but no swipe-dismiss (prior P0-6); playlist detail breaks at 390px (prior P0-7); hover-only controls (prior P0-8).

    ## Files to change

    `src/routes/+layout.svelte`, `src/lib/components/Common/BottomNav.svelte`, FullPlayer, `playlist/[id]/+page.svelte`, `app.css`

    ## Implementation approach

    Reactive `isMobile` via `matchMedia('(max-width: 767px)')` + listener; controller/shell switch on change (re-init player controller safely). Settings entry in BottomNav. Visible close + swipe-down dismissal on FullPlayer (pointer events), no focus trap, body scroll lock correct. 390px playlist grid fix. Touch-reachable controls (ties to 28).

    ## Acceptance criteria

    - resize across 768 swaps shell + controller
- Settings reachable on mobile
- swipe + button dismiss
- 390px playlist usable

    ## Tests required

    Unit: matchMedia mock crossing threshold re-renders shell + controller selection. Component: BottomNav has Settings. Playwright mobile viewport: 390px playlist, FullPlayer dismiss.

    ## CI gate

    vitest + playwright

    ## Evidence required

    test names; mobile e2e results
