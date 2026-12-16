# Phase 0 — Repository truth (2026-10-05)

Factual inventory taken **before** any code change in this pass. Every row is measured or
read from the working tree, not inferred from the ticket tracker.

## Git state

- Branch `master`, **no remotes configured** (`git remote -v` empty).
- Last commit `9d83dd3 feat(ui): design + mobile polish pass and Playwright e2e harness`.
- Working tree: **256 entries** changed/untracked — 140 tracked files modified
  (`+28239 / −3442`), the rest untracked (new routes, `mpris.rs`, `stream_protocol.rs`,
  `token.rs`, `rating.rs`, `.github/workflows/release.yml`, `docs/adr/0003-0004`, …).
- **No work is committed.** Everything below sits in the working tree.

## Test baseline (measured this session)

| Gate            | Command                        | Result                                        |
| --------------- | ------------------------------ | --------------------------------------------- |
| Vitest          | `npm run test`                 | **101 files / 1452 tests PASS**               |
| Vitest caveat   | same run                       | 1 unhandled rejection (`EnvironmentTeardownError`, `player.test.ts` teardown) — not a test failure |
| svelte-check    | `npm run check`                | **0 errors, 0 warnings**                      |
| ESLint          | `npm run lint`                 | **0 errors**                                  |
| Rust            | `cargo test --all`             | **475 passed, 0 failed**                      |
| Playwright      | `npx playwright test --list`   | **139 tests / 12 files**                      |
| Screen gallery  | `authenticated-screens public-screens` | **32 passed**                          |

The brief quotes 968 Vitest / 268 Rust / 109 Playwright as the starting baseline. The tree
has moved well past all three.

## Backlog state

`.scratch/resonance-premium/` holds 41 tickets + `map.md`. **All 41 carry `Status: resolved`.**
The tracker is an assertion, not evidence — the items below were re-checked against code.

### Re-verified as genuinely implemented (spot audit of every P0)

| Brief claim                                          | Code reality                                                                                                   | Verdict    |
| ---------------------------------------------------- | -------------------------------------------------------------------------------------------------------------- | ---------- |
| Password hashing in frontend JS                      | `spark-md5` absent from `package.json`; `derive_subsonic_token` is a Rust command (`commands/token.rs`)          | Fixed      |
| Credential-bearing `<audio src>`                     | `buildStreamUrl()` → `stream://localhost/<id>[?maxBitRate=N]`; scheme registered `lib.rs:192`                    | Fixed      |
| Queue not scoped by `server_id`                      | `migrate_queue_state_scoping` (`db.rs:553`) rebuilds to a per-server PK                                         | Fixed      |
| Error code 40 → "Session expired"                    | `40 => (Reauth, "Wrong username or password.")` (`subsonic_client.rs:158`)                                      | Fixed      |
| Raw backend errors in UI                             | `safeErrorDetail()` in `SyncProgressBar.svelte:23`                                                              | Fixed      |
| Scrobble default ON                                  | default OFF (ticket 06 answer; `prefs.ts`)                                                                     | Fixed      |
| `requireHttps` default OFF                           | default ON for public hosts (`hostClass.ts:124` → `block`)                                                     | Fixed      |
| `isMobile` set once in `onMount`                     | `let isMobile = $derived(viewport.isMobile)` (`+layout.svelte:36`)                                              | Fixed      |
| Settings missing from mobile nav                     | `BottomNav.svelte:14` `{ href: '/settings', label: 'Settings' }`                                                | Fixed      |
| Undefined CTA colour tokens                          | zero matches for `text-danger`/`bg-danger`/`var(--danger`; `--button-danger-*`/`--button-warning-*` defined     | Fixed      |
| Now Playing is a dialog                              | `src/routes/now-playing/+page.svelte` + `queue/` exist as routes                                                | Fixed      |
| No MPRIS                                             | `src-tauri/src/mpris.rs` (untracked, wired)                                                                     | Fixed      |
| `unsafe_code = "forbid"`                             | `src-tauri/Cargo.toml:40`                                                                                       | Holds      |
| Telemetry absent                                     | no analytics/SDK imports; `metrics.ts` is in-memory only; `privacy-docs.test.ts` asserts the docs don't claim it | Holds      |

### Genuine gaps found this pass (not covered by any resolved ticket's evidence)

1. **Volume missing from the expanded player.** `NowPlaying.svelte` (mini) has a working
   volume slider (`:280–310`, with the native-audio disabled path); `FullPlayer.svelte`
   — the `/now-playing` destination — has **no volume control at all**. §7 requires it.
2. **Crossfade / preload state is nowhere surfaced.** `player.svelte.ts` implements the
   crossfade ramp and `_crossfadeBlocked`, but the FullPlayer shows none of it.
3. **Vinyl treatment defaults OFF** (`getVinylMode()` → `=== 'true'`, `prefs.ts:97-100`),
   so the default `/now-playing` is a plain art card. The brief specifies a setting to
   *disable or simplify* the treatment — i.e. it should be the default experience.
4. **The disc has no grooves.** `FullPlayer.svelte:394-397` renders `vinyl-disc` +
   `vinyl-label` + `vinyl-hole` only. No groove rings, no sleeve lip, no tonearm.
5. **Hover-only controls on Downloads.** `downloads/+page.svelte` has 2 functional buttons
   (Play, Delete) using `opacity-0 group-hover:opacity-100` with **no `hover:none` guard and
   no overflow-menu fallback** — unlike `AlbumCard`, `QueuePanel` (both guarded) and
   `TrackRow` (coarse-pointer `.row-actions{display:none}` + overflow toggle). Invisible on touch.
6. **Landing hero bug.** `Landing.svelte:166-178` hardcodes the track number `3` for every
   non-current row — two rows both render "3", the current row renders nothing.
7. **Landing claim drift.** `Landing.svelte:33` promises "Original files, not transcodes",
   yet `prefs.ts:107` exposes `maxBitRate` transcoding and `buildStreamUrl()` passes it to
   the server. The claim is stronger than the behavior (§11).
8. **Landing protocol jargon in the eyebrow.** `Landing.svelte:104` "Local-first Subsonic
   client" is the first words above the fold (§6 / §5 "unexplained protocol terminology").
9. **Landing missing §6 sections**: listening ritual, product surfaces, trust/privacy block.
   Current order is hero → trust strip → features → how-it-works → CTA.
10. **Decorative waveform.** `Landing.svelte:18-23,144-157` — a deterministic bar chart with
    no data behind it (§5 "decorative charts with no meaning").

## Design research already on file

`docs/design-references/` holds a real evidence package for **all 10 sources the brief lists**
(`sites.md`, `extracted/*.md` × 10, `decisions.md` 15-row decision table with measured values,
`design-brief.md` with a phase-by-phase implementation log). Method: Playwright computed-style
census + accessibility probe + contact sheets. **MD Vinyl was not captured** (App Store page,
not browsed in that pass) — noted as a limitation rather than claimed.

## What Phase 0 does *not* establish

- Whether the 41 `resolved` tickets' acceptance criteria all hold — this pass re-verified the
  P0 security set only.
- Anything about Android, signing credentials, or a live Navidrome server: **not verified in
  this environment.**
