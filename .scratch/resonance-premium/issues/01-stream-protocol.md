    # 01 — Credential-free stream:// protocol

    Type: task
    Status: resolved
    Priority: P0
    Owner: security-secrets-credential-engineer, engineering-identity-access-engineer
    Blocked by: -

    ## Problem

    Frontend mints `u`/`t`/`s` Subsonic stream URLs (`buildSubsonicUrl` in `src/lib/services/subsonic.ts`, called from `player.svelte.ts:91,106`) and loads them into `<audio src>`, exposing reusable bearer material to webview scripts, DevTools, media-element inspection and HTTP sniffing.

    ## Files to change

    `src-tauri/src/lib.rs` (register `stream` scheme mirroring `cover`), `src-tauri/src/subsonic_client.rs` (mint URL from AuthState), `src/lib/stores/player.svelte.ts`, `src/lib/services/subsonic.ts`, `src/lib/services/coverart.ts` (stop using buildSubsonicUrl for stream)

    ## Implementation approach

    Register `stream://localhost/<trackId>?maxBitRate=N` asynchronous URI scheme. Rust reads AuthState, mints authenticated Subsonic stream URL server-side, proxies/redirects the response with Range support so seek works. Frontend only ever emits `stream://…` ids; `resolveSource`/`toQueuedTrack` return credential-free URLs. Keep `file://` and download paths untouched.

    ## Acceptance criteria

    - `<audio src>` contains no `u`, `t`, `s` params
- seek, duration, retry, crossfade, preload, error handling preserved
- Rust mints URL only from stored auth state
- residual exposure documented in SECURITY.md

    ## Tests required

    Unit: player resolveSource returns stream:// with no credential params. Rust: protocol handler mints URL from AuthState, 401 without auth, Range honored. E2E: audio element src has no [?&][uts]=

    ## CI gate

    cargo test + vitest + playwright

    ## Evidence required

    E2E assertion output; test names; SECURITY.md diff
