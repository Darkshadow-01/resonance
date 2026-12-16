    # 28 — Accessibility repairs

    Type: task
    Status: resolved
    Priority: P0
    Owner: engineering-frontend-developer, testing-reality-checker
    Blocked by: 24

    ## Problem

    Home tablist dangling aria-controls/no roving tabindex/no arrows; TrackRow role=button destroys SR name + invalid nested buttons; StarButton no aria-pressed; disabled drops focus; seek slider lacks aria-valuetext/Home/End/PageUp/Down; +error has h2 no h1; playlist rename loses h1; truncation no affordance; queue controls unlabeled; AlbumCard hover-only + button-in-anchor; volume slider visually dead.

    ## Files to change

    `src/routes/+page.svelte` (tablist), `src/lib/components/Library/TrackRow.svelte`, `StarButton`, `AlbumCard.svelte`, seek/volume sliders, `src/routes/+error.svelte`, `playlist/[id]/+page.svelte`, queue rows, `app.css`

    ## Implementation approach

    Fix each per brief item 34: proper tablist semantics + roving tabindex + arrow keys; TrackRow becomes real button or group with labelled primary action, no nested buttons; aria-pressed on star; preserve focus on disabled; slider aria-valuetext + full keyboard set; h1 on error + rename; title/full-text affordance; labelled queue move controls; AlbumCard focus-visible reveal + (hover:none) + StarButton outside anchor; volume slider visible track/thumb.

    ## Acceptance criteria

    - every listed failure fixed
- no new violations

    ## Tests required

    Per-component a11y tests (roles, names, tabindex, aria-*, keyboard events). axe-style assertions where practical.

    ## CI gate

    vitest + playwright a11y

    ## Evidence required

    test names per component
