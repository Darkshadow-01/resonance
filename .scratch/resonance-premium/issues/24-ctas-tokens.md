    # 24 — Invisible security CTAs fixed

    Type: task
    Status: resolved
    Priority: P0
    Owner: engineering-frontend-developer
    Blocked by: -

    ## Problem

    `--color-yellow-600`/`--color-red-600` don't exist; 'Connect Anyway'/'Connect Over HTTP' render with no background; `.btn-danger` unused; WCAG AA unverified.

    ## Files to change

    `src/design-tokens.css`, `src/app.css`, login + any danger CTA components, contrast tests

    ## Implementation approach

    Add missing tokens (or switch to semantic classes: `.btn-danger`, `.btn-warning`) with full state sets: background, text, hover, focus-visible, active, disabled, pressed. Verify WCAG AA contrast ratios in tests.

    ## Acceptance criteria

    - CTA visible with background
- all interaction states defined
- AA contrast (4.5:1 normal / 3:1 large)

    ## Tests required

    Contrast unit tests computing ratios from token values; component render test asserting class/token applied.

    ## CI gate

    vitest

    ## Evidence required

    contrast test numbers; screenshot
