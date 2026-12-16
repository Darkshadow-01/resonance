    # 08 — CSP img/media egress scoped

    Type: task
    Status: resolved
    Priority: P0
    Owner: security-architect
    Blocked by: 01

    ## Problem

    `tauri.conf.json` CSP: `media-src http: https: blob:` and `img-src 'self' http: https: data: cover:` allow arbitrary host egress; `SECURITY.md` claims may not match.

    ## Files to change

    `src-tauri/tauri.conf.json`, CSP builder if runtime-computed, `SECURITY.md`, `src/lib/services/__tests__/csp.test.ts`

    ## Implementation approach

    Scope `img-src`/`media-src` to `'self'`, `data:`, `blob:`, `cover:`, `stream:` plus the configured server origin(s) — compute at runtime where practical (Tauri CSP with dynamic origins via `app.security.csp` replacement on server save), otherwise tighten to `http://localhost:* https:` patterns that still permit configured servers. Reconcile SECURITY.md text with actual CSP string.

    ## Acceptance criteria

    - no arbitrary-host img/media egress
- configured server covers/streams still load
- SECURITY.md matches tauri.conf.json byte-for-byte intent

    ## Tests required

    csp.test.ts asserting policy contains stream:/cover: and does not contain bare `media-src http: https:`. E2E: cover art + playback still work.

    ## CI gate

    vitest + playwright + cargo check

    ## Evidence required

    csp test output; SECURITY.md diff
