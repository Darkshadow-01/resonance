    # 19 — Playback error classification

    Type: task
    Status: resolved
    Priority: P1
    Owner: engineering-frontend-developer
    Blocked by: 04, 18

    ## Problem

    Playback errors collapse into generic toasts; no distinction between unreachable/missing/expired/permission/unsupported/network; silent skips possible.

    ## Files to change

    `src/lib/stores/player.svelte.ts`, `src/lib/stores/audio_controller.ts`, `src/lib/utils/redact.ts`, toast surfaces

    ## Implementation approach

    Classify from structured backend error codes (ticket 04) + media element error codes into causes. Map to safe user-facing states: retry once for transient; preserve queue position; inline 'skipped' state + toast for unrecoverable.

    ## Acceptance criteria

    - each cause has distinct copy
- one retry for transient
- queue position preserved
- skipped-track visible state

    ## Tests required

    Unit per cause: fixture error → expected user state + no raw text. Retry-once test. No-silent-skip test.

    ## CI gate

    vitest

    ## Evidence required

    test names
