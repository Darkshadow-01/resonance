# Resonance RC Audit (Phase D)

**Date:** 2026-09-24  
**Commit baseline:** `c2163bc` (Wave 1–3) + prettier format pass + **deep appsec pass** (uncommitted at time of write)  
**Verdict:** **RC-ready for beta distribution** with documented known limitations. Deep pass closed Android cleartext gap, ID-encoding injection, error redaction, crossfade re-resolve.

Labels: **Verified in code** = read source · **Verified by test** = automated test green · **Inferred** = reasoned from code · **Not yet verified** = needs manual/runtime check.

> **Accuracy note (2026-10-05, ticket 41):** this audit is a point-in-time
> record of 2026-09-24. Everything below was true _on that date_; several
> findings and follow-ups have since been closed — see [`CHANGELOG.md`](../CHANGELOG.md)
> for current status. Superseded items:
>
> - **"media still loads credentialed stream URLs in webview memory"** → closed:
>   playback now goes through the credential-free `stream://` protocol (webview
>   never holds `u`/`t`/`s`); follow-up #7 is done.
> - **"rate limiter restarts"** → closed: lockout state persists in SQLite with
>   exponential backoff (30 s → 15 min cap).
> - **"rate limiter resets on restart" (§ stale-claims table)** → closed as above.
> - **"`getArtistInfo2` / `getSong` not wired; no track route"** → closed: artist
>   bio renders (plain text) and `/track/[id]` exists (follow-up #2).
> - **"MPRIS / OS media keys confirmed not wired"** → closed: `mpris.rs` +
>   `mpris-server` shipped, unit-tested (follow-up #3); live desktop session still
>   manually unverified.
> - **"Log export UI not implemented"** → closed: JSON export lives on the hidden
>   `/diagnostics` page (follow-up #4; location is `/diagnostics`, not Settings →
>   Troubleshooting).
> - **"Playwright not in CI"** → closed: `ci.yml` runs an `e2e` job and a
>   `ci-success` aggregate required check (follow-up #1).
> - **Counts (488 vitest / 170 Rust / 7 specs / "3 CI jobs")** → stale: suites are
>   now 1,400+ vitest / 470+ cargo / 129 e2e tests; CI is 12 jobs + `ci-success`.
> - Follow-up #5 (batch queue-restore URL resolution) is **moot** — persisted queue
>   rows carry no URL at all (id + metadata only); the credential-free `stream://`
>   URL is built at play time, so restore has nothing to mint.
> - Follow-up #7 (IPC streaming proxy) → done (that _is_ the `stream://` protocol).
> - Follow-up #6 (transitive `glib` RUSTSEC) and #8 (Android keychain smoke) remain
>   open/accepted.

---

## 1. Security

| Check                                             | Result               | Evidence                                                                                          |
| ------------------------------------------------- | -------------------- | ------------------------------------------------------------------------------------------------- |
| No `{@html}` / `innerHTML` / `insertAdjacentHTML` | **Verified in code** | grep `src/` → 0 hits                                                                              |
| Credentials in OS keychain only                   | **Verified in code** | `auth.ts` → `secureStorage` only; no `localStorage` password/token                                |
| Queue persisted without stream URLs               | **Verified by test** | `commands/queue.rs` tests assert no `u`/`t`/`s` in JSON                                           |
| Error messages strip URLs/tokens                  | **Verified in code** | `error.rs` strips `u=`/`t=`/`s=` query params                                                     |
| SSRF: 3-hop same-host redirects                   | **Verified in code** | `subsonic_client.rs`, `download_manager.rs`, `cover_cache.rs`                                     |
| Cover art credential-free in Tauri                | **Verified in code** | `coverart.ts` → `cover://localhost/...` when `__TAURI_INTERNALS__`                                |
| Login rate limit (3 fail → 30s)                   | **Verified by test** | `rate_limit.rs` 8 tests green                                                                     |
| Require HTTPS pref blocks HTTP login              | **Verified by test** | `login/__tests__/page.test.ts`                                                                    |
| CSP present                                       | **Verified in code** | `tauri.conf.json` `app.security.csp`                                                              |
| Capabilities minimal                              | **Verified in code** | `capabilities/default.json`: core/opener/secure-storage/native-audio only                         |
| `unsafe` forbidden in Rust                        | **Verified in code** | grep `src-tauri/src` → 0 `unsafe`                                                                 |
| No `println!`/`dbg!` in src-tauri                 | **Verified in code** | grep → 0                                                                                          |
| npm audit high                                    | **Verified by test** | `npm audit --audit-level=high` → 0 vulnerabilities                                                |
| cargo audit                                       | **Verified by test** | exit 0; 7 **allowed** warnings (unmaintained `unic-*`, unsound `glib` — transitive, not app code) |
| Server-controlled IDs percent-encoded             | **Verified by test** | `subsonic_client.rs` encode tests; download/star/getAlbum/getPlaylist                             |
| Frontend auth-param redaction                     | **Verified by test** | `src/lib/utils/__tests__/redact.test.ts`                                                          |
| Android release cleartext disabled                | **Verified in code** | `network_security_config.xml` main `cleartextTrafficPermitted="false"`; debug override `true`     |
| Android `allowBackup=false`                       | **Verified in code** | `AndroidManifest.xml` application tag                                                             |
| Queue DTO never serializes `url`                  | **Verified by test** | `dto_serialize_never_contains_url_or_auth_params`                                                 |

**Findings fixed this deep pass:**

- **P1 (was):** Android `network_security_config` permitted cleartext globally even when release `usesCleartextTraffic=false` (networkSecurityConfig wins). → fixed: main config HTTPS-only; debug source-set override for LAN.
- **P1 (was):** Android missing `allowBackup="false"` (default backup could export app data). → fixed.
- **P2 (was):** server-controlled `id` params unencoded in getAlbum/getPlaylist/star/unstar/download (query injection). → fixed + tests.
- **P2 (was):** login toast/console could echo raw error strings containing `u`/`t`/`s`. → fixed via `sanitizeErrorMessage` / `redactAuthInText`.
- **P2 (was):** crossfade used stored `next.url` without re-resolve. → fixed: resolve at fade start; finish uses element src.

**Residual (accepted, documented) — updated 2026-10-05:** media loads through the credential-free `stream://` protocol (the streaming-proxy follow-up **is** done); MD5 token replayable if captured; HTTP allowed after explicit confirm unless Require HTTPS on; rate-limiter state now persists in SQLite. Remaining: the salt/token pair lives in webview JS memory for the session, and the native mobile player receives a credentialed URL via `mint_stream_url`.

---

## 2. Privacy

| Check                             | Result               | Evidence                                                                           |
| --------------------------------- | -------------------- | ---------------------------------------------------------------------------------- |
| No telemetry/analytics/crash SDK  | **Verified in code** | no sentry/mixpanel/posthog imports in `src/` or `src-tauri/`                       |
| localStorage = prefs only         | **Verified in code** | volume, speed, require_https, replaygain, scrobble, recent_searches, restore_queue |
| No `console.log` in src           | **Verified in code** | only `console.error` on failure paths                                              |
| Tracing defaults to `warn`        | **Verified in code** | `lib.rs` EnvFilter default `"warn"`                                                |
| `server_msg` never reaches UI     | **Verified in code** | `user_facing_auth_message` / `user_facing_api_message` fixed strings               |
| `wipe_all_data` covers all stores | **Verified by test** | `privacy.rs` tests                                                                 |

**Findings:** none.

---

## 3. Reliability

| Area                                           | Status               | Notes                                                   |
| ---------------------------------------------- | -------------------- | ------------------------------------------------------- |
| Search race (stale results)                    | **Fixed Wave 2**     | generation counter in `search/+page.svelte`             |
| Playback error → retry once → skip             | **Verified in code** | `player.svelte.ts` `onError` + `_errorRetried`          |
| Queue persist debounced + flush on hide/unload | **Verified in code** | 300ms debounce; `visibilitychange`/`beforeunload` flush |
| Scrobble offline queue + backoff               | **Verified by test** | 1m/5m/30m, drop after 3 attempts                        |
| Stream URL re-resolve at play time             | **Verified in code** | `resolvePlayUrl` skips `file://`, falls back            |
| Restore queue re-resolves URLs                 | **Verified in code** | DTO has no `url`; resolve per track                     |
| Sync starred non-fatal                         | **Verified in code** | `sync_engine.rs` warn + keep local on failure           |
| Playlist CRUD errors surface in UI             | **Verified in code** | toast messages on create/rename/delete/add/remove       |

**Inferred residual risks (accepted for beta):**

- Large queue restore is sequential `resolveSource` (N awaits) — fine for typical queues; could batch later.
- ~~Single shared SQLite `Mutex` — no per-server isolation~~ **closed**: every row carries `server_id`, `queue_state` is keyed by `server_id`, and reads/writes/scrobble flush/downloads are scoped to the active server (legacy single-server DBs are migrated in place). The single `Mutex<Connection>` itself remains by design.

---

## 4. Test coverage

Counts re-measured **2026-10-05** (the 488/170/7 figures in the original audit are superseded):

| Suite                      | Count                | Status                          |
| -------------------------- | -------------------- | ------------------------------- |
| Vitest                     | **1435** (100 files) | green                           |
| Rust                       | **475**              | green                           |
| Playwright E2E             | **129**              | green; runs in the CI `e2e` job |
| svelte-check               | 0 errors, 0 warnings | green                           |
| ESLint                     | 0 problems           | green                           |
| Prettier                   | all files            | green                           |
| cargo fmt                  | clean                | green                           |
| cargo clippy `-D warnings` | clean                | green                           |

**Coverage gaps (not RC-blocking):**

- No integration test against a **live** Navidrome server (manual smoke in §8 recommended before release).
- No fuzzing of the Subsonic JSON envelope (bounded by 20MB cap + serde).
- No device/emulator evidence for Android; no live GNOME/KDE session evidence for MPRIS.

---

## 5. Build / CI

| Check             | Status                                                                                                                                                                                                       |
| ----------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `npm run build`   | green (esbuild CSS warnings only — Tailwind `file:line` utility, cosmetic)                                                                                                                                   |
| CI `format:check` | **was red** (39 files) → **fixed** prettier pass                                                                                                                                                             |
| CI jobs           | 12 jobs + `ci-success` aggregate (format, clippy, ts-check, lint, vitest, cargo test, migration, e2e, cargo audit, npm audit, build, gitleaks) — **configured, never executed against a remote (no origin)** |
| cargo audit in CI | exit 0 with allowed warnings                                                                                                                                                                                 |

**Action taken:** repo-wide `prettier --write` (format-only diff, 27 files).

---

## 6. Known limitations (re-verified)

| Limitation                                 | Status (re-verified 2026-10-05)                                                     |
| ------------------------------------------ | ----------------------------------------------------------------------------------- |
| `getArtistInfo2` / `getSong` / track route | **closed** — artist bio renders, `/track/[id]` exists                               |
| Frontend error surface                     | **closed** — `src/routes/+error.svelte` + global error hooks (no `error.ts` loader) |
| MPRIS / OS media keys                      | **implemented, unit-tested** — live GNOME/KDE session **still unverified**          |
| Log export                                 | **closed** — JSON export on the hidden `/diagnostics` page                          |
| Playwright in CI                           | **closed** — `e2e` job in `ci.yml`                                                  |
| Rate limiter persistence                   | **closed** — SQLite `rate_limit_state`, exponential backoff                         |
| No cert pinning                            | open, documented                                                                    |
| MD5 token auth                             | open — protocol-mandated, documented                                                |
| Release signing / updater                  | open — **deliberately deferred**, documented in `RELEASE.md`                        |
| Android device verification                | open — builds exist, no device/emulator evidence                                    |
| Live Navidrome integration test            | open — no such test in any suite                                                    |

---

## 7. Doc truth (Wave 3)

SECURITY.md, PRIVACY.md, PRD, TRD, PHASE_1_SPEC, implementation-plan, `memory/architecture.md`, CHANGELOG — aligned with code as of Wave 3.

---

## 8. Recommended pre-release smoke (manual, Not yet verified)

1. Login HTTPS + HTTP (confirm flow) + Require HTTPS on/off.
2. Full sync large library (>5k tracks).
3. Play / pause / seek / next / prev / shuffle / repeat.
4. Offline: download track → airplane mode → play `file://`.
5. Playlist create/rename/delete/add/remove against real Navidrome.
6. Star/unstar + getStarred2 reconcile after external change.
7. Delete All Data → re-login clean.
8. Scrobble to server with Last.fm enabled (if used).

---

## 9. Verdict

**Conditional ship** (self-hosted Navidrome, latest beta only) — _conditional on running the §8 manual smoke against a live server first; no automated test exercises one._

Plain answers to the deep-audit questions:

1. **Primary credentials over HTTPS?** **Acceptable under these conditions:** keychain-only storage, no password at rest, queue credential-free, stream URLs credential-free, redirects same-host, CSP `script-src 'self'`, no telemetry, wipe path complete. Residual: the MD5 token is protocol-mandated and replayable if captured; the salt/token pair sits in webview JS memory for the session; the native mobile player holds a credentialed URL while playing (not on disk).
2. **Primary credentials over HTTP on LAN?** **Not acceptable for untrusted networks.** Cleartext captures the token triple. OK only on a network you trust after the explicit confirm flow. **Recommend Require HTTPS on** for anything beyond home LAN. Android release now blocks cleartext at the OS config level.
3. **Android secure-storage path verified?** **Partially verified in code:** plugin is `tauri-plugin-secure-storage`; release cleartext off; `allowBackup=false`. **Not yet verified by runtime extraction test** (emulator/keychain dump) — list as release smoke item before Play public track.
4. **Most likely real-world compromise?** (a) user pastes password into a fake “Navidrome” login over HTTP; (b) local malware reads keychain/OS session; (c) malicious Navidrome server (user-chosen) serves hostile content — client trusts server by design; (d) physical unlocked machine. XSS/script injection is low: no `{@html}`, CSP blocks remote scripts.
5. **Unacceptable for public beta?** Shipping **unsigned** installers without `SHA256SUMS`; claiming “secure”; enabling Android cleartext in release (now fixed); storing passwords (never done); default Require-HTTPS off **without** the confirm UI (confirm UI exists). None of the fixed items remain open.

No P0. Beta OK with the conditions above.

---

## 10. Follow-ups (post-beta backlog)

1. Wire Playwright into CI (optional job, Linux webkit/chromium).
2. `getArtistInfo2` artist bio + optional track detail route.
3. MPRIS native plugin (Linux media keys).
4. Log export (redacted) in Settings → Troubleshooting.
5. Batch queue-restore URL resolution.
6. Evaluate transitive `glib` RUSTSEC-2024-0429 when Tauri upgrades.
7. Optional: IPC streaming proxy so webview never holds credentialed stream URLs (larger redesign).
8. Optional: runtime Android keychain extraction smoke before Play distribution.
9. Commit deep-pass changes (redact, encode, Android configs, docs) when ready.

---

## 11. Verification commands (re-run before tag)

```bash
npm run check && npm run lint && npm run format:check && npm run test && npm run build
cd src-tauri && cargo fmt -- --check && cargo clippy --all-targets --all-features -- -D warnings && cargo test --all && cargo audit
npm audit --audit-level=high
```
