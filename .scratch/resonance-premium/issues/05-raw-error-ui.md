    # 05 — No raw backend errors in UI

    Type: task
    Status: resolved
    Priority: P0
    Owner: engineering-frontend-developer, security-ai-generated-code-auditor
    Blocked by: -

    ## Problem

    `SyncProgressBar.svelte:125` renders `syncProgress.error` raw; `+page.svelte:509` renders `syncError` raw. Other toasts/dialogs/settings surfaces unaudited.

    ## Files to change

    `src/lib/components/Common/SyncProgressBar.svelte`, `src/routes/+page.svelte`, all toast/dialog/error surfaces, `src/lib/utils/redact.ts`

    ## Implementation approach

    Route every backend-shaped error through `sanitizeErrorMessage` at the single display boundary per surface. Add an ESLint-visible convention (or test) that fails when a known raw error state variable is interpolated without sanitization.

    ## Acceptance criteria

    - zero raw backend error interpolation in rendered output
- all toasts/dialogs/progress/settings/error-boundary surfaces audited

    ## Tests required

    Unit per surface: render with a raw backend error fixture, assert output is sanitized (no 'AppError', no backend path, no server_msg). Grep audit documented.

    ## CI gate

    vitest + lint

    ## Evidence required

    test names; audit table of surfaces
