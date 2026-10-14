    # 23 — Global error handlers + Rust panic hook

    Type: task
    Status: resolved
    Priority: P1
    Owner: engineering-software-architect
    Blocked by: 05

    ## Problem

    No `unhandledrejection`, no `window.onerror`, no Rust panic hook; failures can vanish silently.

    ## Files to change

    app bootstrap (`src/routes/+layout.svelte` or `src/lib/…bootstrap`), `src-tauri/src/lib.rs` / `main.rs`

    ## Implementation approach

    Install handlers at startup: sanitize via `sanitizeErrorMessage`, route to toast + local ring buffer (feeds diagnostics ticket 40). Rust `std::panic::set_hook` logs redacted panic + increments local counter; no network.

    ## Acceptance criteria

    - handlers installed early
- sanitized output only
- panic hook set, no telemetry

    ## Tests required

    Unit: dispatch rejected promise → sanitized toast recorded; window.onerror path. Rust: hook increments counter (test via panic in thread, catch hook output).

    ## CI gate

    cargo test + vitest

    ## Evidence required

    test names
