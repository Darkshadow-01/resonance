    # 26 — Vinyl/sleeve player treatment

    Type: task
    Status: resolved
    Priority: P2
    Owner: engineering-frontend-developer, product-manager
    Blocked by: 25

    ## Problem

    No physical-music identity (`grep -i vinyl src` → 0); brand goal explicitly includes tactile player identity.

    ## Files to change

    FullPlayer component(s), `src/app.css`/`design-tokens.css`, settings toggle, `DESIGN.md`

    ## Implementation approach

    Grooved disc via CSS gradients (repeating-radial), rotation tied to playing state (paused when paused), sleeve art with soft shadow + expansion transition, ambient background from `ambient_color.ts`, optional tonearm. Settings toggle 'vinyl mode'. Full `prefers-reduced-motion` support. No constant animation when paused, no GPU-heavy filters, no copied branding.

    ## Acceptance criteria

    - disc rotates only while playing
- reduced-motion disables rotation/transition
- toggle in settings
- no heavy effects

    ## Tests required

    Component tests: rotation class when playing, static when paused; reduced-motion media query honored; toggle persists. Visual e2e screenshot optional.

    ## CI gate

    vitest + playwright

    ## Evidence required

    test names; screenshot
