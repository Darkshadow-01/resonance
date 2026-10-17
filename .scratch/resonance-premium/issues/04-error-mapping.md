    # 04 — Subsonic error-code mapping from official spec

    Type: task
    Status: resolved
    Priority: P0
    Owner: security-appsec-engineer
    Blocked by: -

    ## Problem

    `subsonic_client.rs:67,87` maps code 40 to 'Session expired' (it is wrong username/password); codes 41/50/60/70 mislabeled; codes 21,22,23,24,42,51,52 invented. Branching on meaningful codes (40/41 re-auth, 50 permission, 70 not-found) absent.

    ## Files to change

    `src-tauri/src/subsonic_client.rs`, error surface consumed by `src/lib/utils/redact.ts` + callers

    ## Implementation approach

    Rebuild mapping table from official Subsonic REST spec error codes (0 generic, 2 server offline, 3 required param, 4 bad API version, 5 incompatible server, 6 trial expired, 7 credential required, 8 LDAP unsupported, 9 license expired, 10 initialisation required, 11 wrong username/password, 16 token match failure, 17 user not found, 18 password too weak, 19 license required, 20 quota exceeded, 30 trial expired?, 40 wrong auth, 41 LDAP token, 50 unauthorized, 60 trial expired, 70 data not found — verify each against spec during implementation). Expose a machine-readable `code` alongside the fixed message so frontend can branch: 40/41→re-auth, 50→permission surface, 70→not-found. Never expose raw `server_msg`.

    ## Acceptance criteria

    - mapping matches official spec
- raw server_msg never in UI
- branch codes reach frontend as structured field
- 401/token-expiry recovery flow triggered by 40/41/credential errors (item 4)

    ## Tests required

    Unit tests per code: input code → expected message + branch kind. Regression: `auth_message_does_not_echo_server_msg` still passes. Frontend: re-auth prompt fired on code 40.

    ## CI gate

    cargo test + vitest

    ## Evidence required

    test names; spec citation in code comment

## Amendment — one scoped exception, for code 70 on the artist index (ticket 61, 2026-10-17)

`getArtists` is the one place where code 70 cannot mean a missing entity: a server
that refuses the artist *index* with 70 has no artists to list, and Navidrome says
exactly that in its own words ("Library not found or empty") — which the UI never
sees, by this ticket's rule. So `get_artists` calls `check_artists_status` instead of
`check_status` and answers:

> `getArtists failed: the server reports an empty library. Nothing on this device was changed.`

The table itself is **unchanged** — 70 still maps to `NotFound` / "The requested data
was not found." for every other code path and endpoint — the UI still receives a
client-authored string and never `server_msg`, and a test asserts code 40 keeps its
own sentence so the exception cannot widen. The second half of that sentence exists
because the local library is deliberately kept when a server reports nothing (ticket
10's empty-set guard), which is what makes a stale library look current; the whole
story is ticket 61.

