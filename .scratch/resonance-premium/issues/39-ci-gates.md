    # 39 — Required CI gates

    Type: task
    Status: resolved
    Priority: P1
    Owner: testing-test-automation-engineer
    Blocked by: all

    ## Problem

    E2E not gating (prior P1-9); no cargo-audit/secret-scan/migration-test jobs; flaky risk.

    ## Files to change

    `.github/workflows/ci.yml` (+ release), playwright config, fixtures

    ## Implementation approach

    Jobs: fmt, clippy, ts-check, lint, vitest, cargo test, playwright e2e, cargo audit, npm audit, production build, DB migration tests, secret/artifact scan. Mark required on PR (document branch protection requirement). Fix flaky tests with fixtures, no blind retries.

    ## Acceptance criteria

    - all jobs present
- failures block (documented + enforced where possible)
- no retry-only flakes

    ## Tests required

    Workflow structure validation; local run of each command.

    ## CI gate

    CI + local verification

    ## Evidence required

    workflow diff; local command results
