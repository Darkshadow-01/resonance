# Resonance — Premium Release Engineering Checklist

> Historical record: captured 2026-10-02, before the remediation. The statuses
> below are the findings at that time, not current state; see
> `.scratch/resonance-premium/map.md` for what shipped.

**Branch:** `master` @ `9d83dd3` + 87-file uncommitted working diff (+6380/−868)
**Baseline (measured 2026-10-02):** Vitest `59 files / 738 tests` passing · Rust `cargo test --all` `228 + 0 + 0` passing.
**Planning location:** `.scratch/` (per `AGENTS.md` → `docs/agents/issue-tracker.md`).

Status legend: `CONFIRMED` · `ALREADY FIXED` · `PARTIAL` · `INVALID` · `REQUIRES IMPLEMENTATION`

---

## P0 — Security, safety, correctness

| ID | Finding | Status | Owner agent(s) | Evidence |
|----|---------|--------|----------------|----------|
| P0-1 | Google Fonts `@import` in `src/app.css:3` blocked by `style-src 'self'` → whole type system falls back; no `.woff2` in repo | CONFIRMED | security-architect, engineering-privacy-engineer | `grep fonts.googleapis src/app.css` → 1 hit; `find static src -name '*.woff2'` → empty |
| P0-2 | `connect-src 'self' http: https:` ≈ unconstrained egress for webview `fetch()` | CONFIRMED | security-architect, security-appsec-engineer | `src-tauri/tauri.conf.json:24` |
| P0-3 | Stream URL `u/t/s` minted in frontend (`buildSubsonicUrl`) and loaded into `<audio>` | CONFIRMED | security-secrets-credential-engineer, engineering-identity-access-engineer | `src/lib/services/subsonic.ts:6`, called from `coverart.ts:29`, `player.svelte.ts:91,106` |
| P0-4 | `allowInsecure` persisted per server but **no persistent visible indicator** in shell | PARTIAL | engineering-privacy-engineer, security-architect | persisted `auth.ts:234`; no indicator component exists |
| P0-5 | `aurora-debug.apk` — 1.24 GB build artifact in working tree (gitignored, untracked) | CONFIRMED | security-secrets-credential-engineer | `ls -la`, `.gitignore` `*.apk` |
| P0-6 | Mobile full-player: close button **now present**, **swipe-to-dismiss absent** (code comment admits it) | PARTIAL | engineering-frontend-developer | `FullPlayer.svelte:176` "There is no swipe-to-dismiss yet" |
| P0-7 | Playlist detail broken at 390px (TrackRow grid + 3 reorder buttons overflow) | CONFIRMED | engineering-frontend-developer | `app.css:437` `.track-row-grid`, `playlist/[id]/+page.svelte:315-350` |
| P0-8 | Hover-only actions (`opacity-0 group-hover:opacity-100`) unreachable on touch | CONFIRMED | engineering-frontend-developer | `TrackRow.svelte:160,168` |
| P0-9 | Genre/year album queries **unbounded** (`get_albums_by_genre_inner`, `get_albums_by_year` — no LIMIT) | CONFIRMED | engineering-database-optimizer | `queries/albums.rs:302,363` |
| P0-10 | `NativeAudioController.setVolume` / `setPlaybackRate` are silent no-ops | CONFIRMED | engineering-frontend-developer, engineering-desktop-app-engineer | `audio_controller.ts:209-210` |
| P0-11 | Crossfade incoming-element failure silently aborts; no user-facing signal | CONFIRMED | engineering-frontend-developer | `player.svelte.ts:551` `.catch(() => { this._crossfading = false })` |

## P1 — Product, performance, integration

| ID | Finding | Status | Owner agent(s) | Evidence |
|----|---------|--------|----------------|----------|
| P1-1 | `run_delta_sync` registered (`lib.rs:167`) with **zero frontend callers** | CONFIRMED | engineering-database-optimizer, engineering-software-architect | `grep run_delta_sync src` → no non-test hits |
| P1-2 | `sync_tracks` sequential one-`get_album`-per-album N+1, no concurrency | CONFIRMED | engineering-database-optimizer | `sync_engine.rs:432` |
| P1-3 | Missing composite indexes `(server_id, created)`, `(server_id, album_id)` | CONFIRMED | engineering-database-optimizer | `db.rs:164-174` index list |
| P1-4 | No sort/filter UI anywhere | CONFIRMED | engineering-frontend-developer, engineering-software-architect | `grep sortBy src` → 0 |
| P1-5 | No list virtualization | CONFIRMED | engineering-frontend-developer | `grep virtual src` → 0 |
| P1-6 | No command palette despite `docs/command-palette-ux.md` | CONFIRMED | engineering-frontend-developer, specialized-workflow-architect | `glob **/*[Pp]alette*` → none in `src/` |
| P1-7 | No MPRIS / global media shortcuts | CONFIRMED | engineering-desktop-app-engineer | `grep mpris src-tauri/src` → 0 |
| P1-8 | `getSimilarSongs` / `getRandomSongs` / `getTopSongs` / `getNowPlaying` unused; local Fisher–Yates stands in | CONFIRMED | engineering-software-architect | `subsonic_client.rs` API surface |
| P1-9 | E2E not in required CI (Rust tests **are** in CI now — that finding is stale) | PARTIAL | testing-test-automation-engineer | `.github/workflows/ci.yml` has `rust` job, no `e2e` job |
| P1-10 | Search clear button only in empty state; native cancel hidden with no inline replacement | PARTIAL | engineering-frontend-developer | `search/+page.svelte:223`, `app.css:183` |

## P2 — Premium experience

| ID | Finding | Status | Owner agent(s) | Evidence |
|----|---------|--------|----------------|----------|
| P2-1 | No vinyl / physical now-playing treatment (goal explicitly named) | CONFIRMED | engineering-frontend-developer, product-manager | `grep -i vinyl src` → 0 |
| P2-2 | `Artwork.svelte` has no `srcset` / `sizes` | CONFIRMED | engineering-frontend-developer | `Artwork.svelte:42-48` |
| P2-3 | No local metrics/diagnostics surface | CONFIRMED | engineering-software-architect, product-manager | `grep metrics src-tauri` → 0 |
| P2-4 | `DESIGN.md` §5 "Measured, not fixed (pre-existing)" block is stale vs. code | CONFIRMED | product-manager, testing-reality-checker | `DESIGN.md:265-270` |

---

## Scope guardrails (from brief)

- **No scope creep** into: podcasts, internet radio, widgets, Android production support, full gapless engine (Symphonia/cpal).
- **Preserve:** Rust-owned keychain auth, SQLite mirror + FTS5 + WAL + offline outbox + cache limits, no telemetry, Tauri deny-by-default permissions, existing error redaction (`error.rs`, `redact.ts`).
- **Never weaken:** CSP, TLS validation, Tauri permissions, credential protection.

## Workstream partition (file ownership — no two agents may edit the same file concurrently)

### Wave 1 (parallel)
- **SEC** → `src/app.css` (top/font region only), `src/fonts.css` (new), `static/fonts/**` (new), `src-tauri/tauri.conf.json`, `src-tauri/src/subsonic_client.rs`, `src/lib/services/{subsonic,coverart,auth}.ts`, `src/routes/login/**`, `src/lib/components/Nav/Sidebar.svelte`, `src/lib/components/Nav/BottomNav.svelte`, `SECURITY.md`, `PRIVACY.md`, `.gitignore`, delete `aurora-debug.apk`
- **DB** → `src-tauri/src/{sync_engine,db}.rs`, `src-tauri/src/queries/**`, `src-tauri/src/commands/sync.rs`, `src-tauri/src/commands/mod.rs`, `src/lib/services/sync*.ts`, `src/routes/+layout.svelte`

### Wave 2 (parallel)
- **FE-VIS** → `src/lib/components/**`, `src/app.css`
- **FE-ROUTES** → `src/routes/**` (except `+layout.svelte`), `src/lib/components/Common/**` — *must not touch `src/app.css`*
- **PB** → `src/lib/stores/**`
- **MPRIS** → `src-tauri/src/lib.rs`, `src-tauri/src/mpris.rs` (new), `src-tauri/Cargo.toml`

### Wave 3
- **CI/TEST** → `.github/workflows/ci.yml`, `tests/e2e/**`
- **PM** → `.scratch/**`, release decision

### Wave 4
- Final verification, docs sync (`SECURITY.md`, `PRIVACY.md`, `DESIGN.md`, `RC_AUDIT.md`), evidence report.
