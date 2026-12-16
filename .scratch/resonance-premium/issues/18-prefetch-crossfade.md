    # 18 — Next-track prefetch + crossfade recovery

    Type: task
    Status: resolved
    Priority: P1
    Owner: engineering-frontend-developer, engineering-software-architect
    Blocked by: 01

    ## Problem

    No prefetch; crossfade defaults 0; every boundary does a network `resolvePlayUrl` round trip; incoming element failure during ramp silently aborts (`player.svelte.ts:551`) leaving no signal (item 29).

    ## Files to change

    `src/lib/stores/player.svelte.ts`, `src/lib/stores/audio_controller.ts`, prefs

    ## Implementation approach

    Prefetch next track URL ahead of boundary; warm shadow `<audio>` using existing crossfade machinery; reuse shadow element for normal advancement. Default crossfade 2s only after reliability test passes, else keep 0 with UI affordance; user can disable. On incoming failure: keep outgoing playing, surface toast, no silent skip.

    ## Acceptance criteria

    - next URL resolved before boundary
- shadow element reused
- default crossfade verified or kept off
- failure → outgoing continues + visible notice

    ## Tests required

    Tests: prefetch called ahead of boundary; crossfade failure keeps outgoing + shows notice; user toggle; reduced-motion respected.

    ## CI gate

    vitest + playwright

    ## Evidence required

    test names
