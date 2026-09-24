# Resonance RC Audit (Phase D)

**Date:** 2026-09-24  
**Commit baseline:** `c2163bc` (Wave 1–3) + prettier format pass  
**Verdict:** **RC-ready for beta distribution** with documented known limitations.

Labels: **Verified in code** = read source · **Verified by test** = automated test green · **Inferred** = reasoned from code · **Not yet verified** = needs manual/runtime check.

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

**Findings:** none P0/P1.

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
- Single shared SQLite `Mutex` — no per-server isolation; multi-server switch reuses same DB (by design for Phase 1).

---

## 4. Test coverage

| Suite                      | Count              | Status                      |
| -------------------------- | ------------------ | --------------------------- |
| Vitest                     | **482** (37 files) | green                       |
| Rust                       | **167**            | green                       |
| Playwright E2E             | 7 specs            | **not in CI** (documented)  |
| svelte-check               | 0 errors           | green                       |
| ESLint                     | 0 errors           | green                       |
| Prettier                   | all files          | green (**fixed this pass**) |
| cargo fmt                  | clean              | green                       |
| cargo clippy `-D warnings` | clean              | green                       |

**Coverage gaps (not RC-blocking):**

- No integration test against live Navidrome (manual smoke recommended before release).
- E2E exists but not wired into CI (`ci.yml` has no Playwright job).
- No fuzzing of Subsonic JSON envelope (bounded by 20MB cap + serde).

---

## 5. Build / CI

| Check             | Status                                                                     |
| ----------------- | -------------------------------------------------------------------------- |
| `npm run build`   | green (esbuild CSS warnings only — Tailwind `file:line` utility, cosmetic) |
| CI `format:check` | **was red** (39 files) → **fixed** prettier pass                           |
| CI jobs           | frontend, rust, security-audit (npm audit + cargo audit)                   |
| cargo audit in CI | exit 0 with allowed warnings                                               |

**Action taken:** repo-wide `prettier --write` (format-only diff, 27 files).

---

## 6. Known limitations (re-verified)

| Limitation                             | Status                                                    |
| -------------------------------------- | --------------------------------------------------------- |
| `getArtistInfo2` / `getSong` not wired | confirmed — artist page uses local albums; no track route |
| No frontend `error.ts`                 | confirmed — Rust maps + UI `instanceof Error`             |
| MPRIS / OS media keys                  | confirmed not wired (`media_session.ts` note)             |
| Log export UI                          | not implemented                                           |
| Playwright E2E not in CI               | confirmed                                                 |
| Rate limiter resets on restart         | documented in SECURITY.md                                 |
| No cert pinning                        | documented                                                |
| MD5 token auth                         | protocol-mandated, documented                             |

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

**Ship beta.** No P0/P1 security or privacy findings. CI green after format fix. Known limitations documented and non-blocking for a self-hosted Navidrome client beta.

---

## 10. Follow-ups (post-beta backlog)

1. Wire Playwright into CI (optional job, Linux webkit/chromium).
2. `getArtistInfo2` artist bio + optional track detail route.
3. MPRIS native plugin (Linux media keys).
4. Log export (redacted) in Settings → Troubleshooting.
5. Batch queue-restore URL resolution.
6. Evaluate transitive `glib` RUSTSEC-2024-0429 when Tauri upgrades.

---

## 11. Verification commands (re-run before tag)

```bash
npm run check && npm run lint && npm run format:check && npm run test && npm run build
cd src-tauri && cargo fmt -- --check && cargo clippy --all-targets --all-features -- -D warnings && cargo test --all && cargo audit
npm audit --audit-level=high
```
