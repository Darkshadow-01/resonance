    # 40 — Local diagnostics + metrics

    Type: task
    Status: resolved
    Priority: P2
    Owner: engineering-software-architect, product-manager
    Blocked by: 23

    ## Problem

    No metrics, diagnostics panel, log export (prior P2-3).

    ## Files to change

    new `src/lib/services/metrics.ts`, diagnostics route/panel (hidden/power-user), log export, Rust counters via panic hook (ticket 23)

    ## Implementation approach

    Local-only metrics: cold start→interactive, search local p95, sync albums/min, playback error rate by cause, IPC p95, queue restore latency, panic count. Hidden diagnostics panel. Log export (file download). All data local; no network.

    ## Acceptance criteria

    - metrics collected locally
- panel reachable (hidden gesture)
- log export works
- zero network egress

    ## Tests required

    Metrics unit tests (recording, p95 calc); export test; egress assertion (no fetch in diagnostics).

    ## CI gate

    vitest

    ## Evidence required

    test names; panel screenshot
