    # 41 — Documentation reconciled with shipped behavior

    Type: task
    Status: resolved
    Priority: P0
    Owner: testing-reality-checker, product-manager
    Blocked by: all

    ## Problem

    README claims `g→q` (nonexistent); privacy claims contradictory; SECURITY.md vs CSP drift; CHANGELOG/README queue-isolation claims false; DESIGN.md stale (prior P2-4); 165 uncommitted files; stale docs generally.

    ## Files to change

    README.md, SECURITY.md, PRIVACY.md, DESIGN.md, CHANGELOG.md, docs/implementation-plan.md, docs/PRD.md, docs/TRD.md, docs/RC_AUDIT.md

    ## Implementation approach

    After all tickets: sweep every documented claim against shipped behavior. Remove/correct false claims (list in report). Ensure no stale references to removed features.

    ## Acceptance criteria

    - zero false claims found by audit
- claims↔behavior mapping table

    ## Tests required

    Doc-claim audit checklist executed; grep for forbidden stale strings.

    ## CI gate

    manual audit + grep tests

    ## Evidence required

    claim audit table; docs diff
