    # 27 — Design-system enforcement

    Type: task
    Status: resolved
    Priority: P1
    Owner: engineering-frontend-developer
    Blocked by: 24

    ## Problem

    110+ unused tokens, 372 inline styles/32 files, 64 raw px, 4 secondary-button styles, 2 focus rings, 5 spinners, 6 durations, 39 `transition-all`, off-scale type.

    ## Files to change

    `eslint.config.js`, `src/design-tokens.css`, `src/app.css`, components across `src/lib/components` + `src/routes`

    ## Implementation approach

    Pragmatic ESLint custom rules (or stylelint-equivalent checks in vitest): no raw hex in components, no raw px in inline styles, no undefined CSS var references, no off-scale font sizes, no raw error text (exists). Collapse to one secondary/danger button, one focus ring, one spinner, one motion scale, one type scale. Delete or wire unused tokens. Remove `transition-all` unless justified.

    ## Acceptance criteria

    - lint rules green across repo
- single button/focus/spinner/motion/type system
- unused tokens gone

    ## Tests required

    Lint run passes; token-usage audit script output (0 orphans); component tests still green.

    ## CI gate

    eslint + vitest

    ## Evidence required

    lint output; audit counts
