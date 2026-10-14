    # 22 — Audio controller no-op fixes

    Type: task
    Status: resolved
    Priority: P1
    Owner: engineering-frontend-developer, engineering-desktop-app-engineer
    Blocked by: -

    ## Problem

    `NativeAudioController.setVolume`/`setPlaybackRate` silent no-ops (`audio_controller.ts:209-210`); platform selection unverified; Android path may break volume/rate.

    ## Files to change

    `src/lib/stores/audio_controller.ts`, selection in `+layout.svelte`

    ## Implementation approach

    Implement real setters against native plugin API; if plugin lacks capability, throw/report rather than silently no-op. Verify controller selected per platform (mobile→native, desktop→HTML). Tests for both.

    ## Acceptance criteria

    - setVolume/setPlaybackRate actually work or surface error
- platform selection correct
- Android path documented/tested

    ## Tests required

    Unit: native controller calls plugin with args; html controller sets audio.volume/playbackRate; no silent swallow.

    ## CI gate

    vitest

    ## Evidence required

    test names; Android marked env-not-verified if no emulator
