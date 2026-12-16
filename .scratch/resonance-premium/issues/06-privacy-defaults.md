    # 06 — Privacy defaults and claims trued

    Type: task
    Status: resolved
    Priority: P0
    Owner: engineering-privacy-engineer, product-manager
    Blocked by: -

    ## Problem

    Landing says scrobbles are opt-in but default is ON (`prefs.ts:73-75` returns true unless 'false'); requireHttps default OFF for everyone (`prefs.ts:130-133`); README/PRIVACY say no telemetry while `docs/implementation-plan.md:119` mentions Sentry; HTTP warning one-time (item 9).

    ## Files to change

    `src/lib/services/prefs.ts`, `src/routes/login/+page.svelte`, landing `src/routes/+page.svelte`, `src/lib/components/Common/Sidebar.svelte` + `InsecureHttpWarning.svelte`, `PRIVACY.md`, `README.md`, `docs/implementation-plan.md`, `docs/PRD.md`, `docs/TRD.md`

    ## Implementation approach

    Scrobble default OFF. Require HTTPS default ON for public/non-local hosts (private/LAN/loopback keep HTTP with explicit persistent per-server acknowledgment stored alongside server record). Persist insecure-HTTP acknowledgment per server; show persistent amber indicator in Sidebar while server is HTTP without TLS. Reversible in Settings with plain-language explanation. Remove Sentry from implementation plan (or mark explicitly-opt-in+unimplemented with privacy ledger — prefer removal).

    ## Acceptance criteria

    - fresh install: scrobbling off
- public http:// host refused by default; LAN http:// allowed only after persisted ack
- amber HTTP indicator persists in shell
- 'no telemetry' literally true everywhere

    ## Tests required

    Unit: default scrobble false; requireHttps behavior per host class (public/lan/loopback); ack persistence round-trip; sidebar indicator renders for acked HTTP server. Doc scan test: no 'Sentry' outside explicit non-goals.

    ## CI gate

    vitest + docs scan

    ## Evidence required

    test names; PRIVACY.md/README diff; screenshot of amber indicator

    ## Answer

    **Shipped.** Gates: `vitest run` **77 files / 1066 tests PASS** (baseline 75/1030) ·
    `eslint` **0 errors** · `svelte-check` **0 errors, 0 warnings**.

    ### What the code does now

    - **Scrobbling OFF by default** — `prefs.getScrobbleEnabled()` is `localStorage
      .getItem(...) === 'true'` (was "anything but 'false'"). `notifyNowPlaying`,
      `submitScrobble`, and `flushScrobbles` all gate on it *before* the IPC call, so a
      fresh install never enqueues anything (nothing to flush later either).
    - **Require HTTPS ON by default** — `prefs.getRequireHttps()` is
      `!== 'false'` (was `=== 'true'`), and `typeof localStorage === 'undefined'` → true.
    - **One host classifier, one policy** — new `src/lib/utils/hostClass.ts`
      (`classifyHost` → loopback/private/public, `hostnameOf`, `httpLoginPolicy` →
      allow/acknowledge/block). Replaces the login route's private inline
      `isPrivateHost` (a second, diverging copy). Fail closed: unparseable input is
      `public`/`block`; `HTTP://` and ` http:// ` classify identically to `http://`;
      `.local/.lan/.internal/.home.arpa` count as LAN (deliberate deviation from a
      literal "everything else is public" so mDNS homelab flows keep working —
      documented in the helper).
    - **Login gate** (`login/+page.svelte`): https → straight through; public http +
      requireHttps → refused with the legacy "HTTPS is required by your security
      settings" copy, *before* any keychain read or network call; loopback/LAN http →
      `hasInsecureAck(server, user)` (keychain, fails closed) short-circuits to login,
      else the one-time warning; public http with requireHttps **off** → typed-hostname
      confirmation **every attempt** (no persisted ack can skip it).
    - **Acknowledgement model** — one store, the existing per-server keychain flag
      `StoredServer.allowInsecure` (keyed by `makeServerId`), no parallel localStorage
      copy. New `auth.hasInsecureAck()` / `auth.setInsecureAck(id, value)`; set reads
      before writing and aborts (KeychainError) on read failure, and keeps the legacy
      flat `allowInsecure` mirror in step for the active server.
    - **Reversible in Settings** — Settings → Security gains "Unencrypted connection
      acknowledged" + **Revoke acknowledgment** (only when `auth.allowInsecure`),
      plain-language, does not sign the user out; Require-HTTPS description rewritten
      to the new semantics. Indicator copy now points at it.
    - **CTAs** — the two cleartext login buttons dropped inline
      `var(--color-yellow-600)` / `var(--color-red-600)` for `.btn-warning` /
      `.btn-danger` (the app.css bridge rules were built for exactly these two
      buttons; app.css is not owned, so they stay and are now unused).

    ### Acceptance criteria

    | Criterion | Evidence |
    |---|---|
    | fresh install: scrobbling off | `prefs.test.ts` "defaults to OFF when the key is absent"; `scrobble.test.ts` "…skips on a fresh install" (now-playing **and** submit) |
    | public http:// refused by default | `hostClass.test.ts` `httpLoginPolicy` "public http:// is blocked while Require HTTPS is on"; `login page.test.ts` "blocks public HTTP when Require HTTPS pref is on (the default)" + capitalised-scheme variant |
    | LAN http:// only after persisted ack | `login page.test.ts` "a remembered acknowledgement skips the warning…", "an unacknowledged loopback host still shows the warning (fail closed)", "Require HTTPS does not block loopback/LAN…"; `auth.test.ts` `hasInsecureAck` round-trip + keychain-failure fail-closed |
    | amber indicator persists in shell | already implemented and covered: `Sidebar.test.ts`, `BottomNav.test.ts` (dock variant), `InsecureHttpWarning.test.ts` — visible at rest, `role="status"` live region, accessible name, Escape/close; renders on `auth.isInsecureConnection` (derived from **both** the stored ack and the URL scheme). `InsecureHttpWarning` RISK copy extended with the Settings pointer (existing `/stays visible for every session/i` assertion still passes). |
    | 'no telemetry' literally true everywhere | repo grep for `sentry|mixpanel|posthog|amplitude|gtag|firebase/analytics` over `src`, `src-tauri/src`, `static` → only the new doc-scan test's own needles; `privacy-docs.test.ts` scans every markdown for a Sentry claim (absence statements allowed) |

    ### Tests added/updated

    - **New** `src/lib/utils/__tests__/hostClass.test.ts` (12) — loopback
      (`localhost`, `127.0.0.1`, `[::1]`, `::1`), private (`10/8`, `172.16/12`,
      `192.168/16`, `169.254/16`, `fd00::1`), public (`8.8.8.8`,
      `myserver.example.com`, near-miss boundaries `11.*`, `172.32.*`, `192.169.*`,
      `169.253.*`), mDNS names, fail-closed input, case/whitespace insensitivity, and
      the full `httpLoginPolicy` matrix.
    - **New** `src/lib/utils/__tests__/privacy-docs.test.ts` (6) — no Sentry claim in
      any markdown; plan/TRD no longer promise telemetry (TRD pins `Crash Reporting:
      None`); PRIVACY.md states scrobble-off-by-default, Require-HTTPS-on-by-default,
      per-server ack + `Revoke acknowledgment`; and PRIVACY.md still avoids the
      at-rest-encryption phrases the Rust test enforces.
    - **Updated** `prefs.test.ts`, `scrobble.test.ts` (defaults), `auth.test.ts`
      (+7: `hasInsecureAck`/`setInsecureAck` round-trip, fail-closed, revoke, grant,
      unknown-id no-op, keychain-abort leaves the blob byte-identical),
      `login/__tests__/page.test.ts` (23: the two block tests now use a public host —
      localhost is no longer what Require HTTPS refuses — mock defaults flipped to
      production defaults, plus ack-skip / ack-fail-closed / typed-confirm / CTA-class
      cases), `settings/__tests__/page.test.ts` (+3 revoke cases),
      `contrast.test.ts` (login CTA assertion now pins the classes, not the inline
      fills it used to require).

    ### Docs trued

    `PRIVACY.md` (defaults, ack lifecycle + revocation, `PRAGMA secure_delete = ON` /
    owner-only `0600` / plaintext-at-rest stated without the banned phrasing,
    scrobble opt-in) · `README.md` (privacy-defaults feature bullet) ·
    `docs/implementation-plan.md` (Sentry bullet removed) · `docs/PRD.md` ("No
    Telemetry At All" instead of "Opt-In Only: … Sentry") · `docs/TRD.md` ("Crash
    Reporting: None…") · `SECURITY.md` (HTTPS policy default **on**, preference
    defaults, limitation line) · `CHANGELOG.md` `[Unreleased]` (stale "default off"
    line corrected + Changed entry).

    ### Left for someone else (not in this ticket's file list)

    - `docs/app-flow.html:307` — "Privacy: Opt-in/out of crash reporting." Only
      remaining false claim found; HTML, outside the owned list.
    - Screenshot of the amber indicator needs a running app + a reachable cleartext
      server (**env-not-verified**); the rendering path itself is covered by the
      three component test files above.
