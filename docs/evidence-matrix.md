# Evidence matrix (§13)

Every row the brief's evidence section asks for, and where its screenshot
lives. Written for ticket 45.

**How to regenerate the whole set:**

```bash
npx playwright test authenticated-screens public-screens evidence
```

Screenshots land in `evidence/screenshots/` (repo-relative, gitignored — the
directory is written by `captureScreenshot`/`captureEvidence` in
`tests/e2e/fixtures/test.ts` and uploaded as a CI artifact by the e2e job) and
in `test-results/screenshots/` for the HTML report. `evidence/` survives across
runs; `test-results/` does not, which is why both are written.

Every row below is anchored on an assertion in the named test first — a
screenshot of a state nobody checked is decoration, not evidence. Each
capturing test also asserts zero app console errors and zero network requests
refused by the policy (two tests — vinyl and expanded player — tolerate the
documented ambient-colour CORS defect, recorded in-spec at
`evidence.spec.ts:110` and `authenticated-screens.spec.ts:312`).

## Verified — captured and asserted

| §13 row                                                                  | Screenshot                                                                       | Asserting test                                                                                      |
| ------------------------------------------------------------------------ | -------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------- |
| Landing, 390                                                             | `landing-phone.png`                                                              | `public-screens.spec.ts` › _landing page renders the signed-out hero and CTA_                       |
| Landing, 768                                                             | `landing-768x1024.png`                                                           | `evidence.spec.ts` › _landing renders at the landing-768x1024 breakpoint_                           |
| Landing, 1024                                                            | `landing-1024x768.png`                                                           | `evidence.spec.ts` › _landing renders at the landing-1024x768 breakpoint_                           |
| Landing, desktop 1280                                                    | `landing-desktop.png`                                                            | `public-screens.spec.ts` › _landing page renders the signed-out hero and CTA_                       |
| Home                                                                     | `home-{desktop,phone}.png`                                                       | `authenticated-screens.spec.ts` › _home shows the greeting, shelf tabs and the seeded library_      |
| Search (results)                                                         | `search-{desktop,phone}.png`                                                     | `authenticated-screens.spec.ts` › _search filters the seeded library and renders results_           |
| Album detail                                                             | `album-{desktop,phone}.png`                                                      | `authenticated-screens.spec.ts` › _album page shows art, metadata and the track list_               |
| Player — collapsed (mini bar)                                            | `player-collapsed-{desktop,phone}.png`                                           | `evidence.spec.ts` › _the player stays collapsed in the mini bar until asked to expand_             |
| Player — expanded (full player)                                          | `player-{desktop,phone}.png`                                                     | `authenticated-screens.spec.ts` › _playing a track opens a working player with a queue_             |
| Vinyl — playing (record turns)                                           | `vinyl-playing-{desktop,phone}.png`                                              | `evidence.spec.ts` › _vinyl mode: the record turns while playing and stops on pause_                |
| Vinyl — paused                                                           | `vinyl-paused-{desktop,phone}.png`                                               | same test, after the `Pause` click                                                                  |
| Queue                                                                    | `queue-{desktop,phone}.png`                                                      | `authenticated-screens.spec.ts` › …_with a queue_ › `Show queue`                                    |
| Settings                                                                 | `settings-{desktop,phone}.png`                                                   | `authenticated-screens.spec.ts` › _settings shows the active server, storage gauge and about block_ |
| Downloads                                                                | `downloads-{desktop,phone}.png`                                                  | `authenticated-screens.spec.ts` › _downloads shows the offline library and its storage totals_      |
| Sync progress (in flight)                                                | `sync-progress-{desktop,phone}.png`                                              | `evidence.spec.ts` › _a full resync shows live phase copy while it is still running_                |
| Empty states                                                             | `empty-search-{desktop,phone}.png`, `empty-queue-{desktop,phone}.png`            | `evidence.spec.ts` › the two empty-state tests                                                      |
| Error surface (404)                                                      | `error-404-{desktop,phone}.png`                                                  | `public-screens.spec.ts` › _unknown route renders the error boundary_                               |
| HTTP / cleartext warning                                                 | `http-warning-{desktop,phone}.png`                                               | `evidence.spec.ts` › _a loopback http:// host gets the cleartext warning_                           |
| Focus-visible ring                                                       | `focus-visible-{desktop,phone}.png`                                              | `evidence.spec.ts` › _keyboard focus draws a visible ring…_                                         |
| Browse / genres, genre detail, artist, playlists, playlist detail, login | `browse-*`, `genre-detail-*`, `artist-*`, `playlists-*`, `playlist-*`, `login-*` | the matching tests in `authenticated-screens.spec.ts` / `public-screens.spec.ts`                    |
| Mobile full player (390)                                                 | `player-phone.png`                                                               | `authenticated-screens.spec.ts` at the phone viewport (same expanded-player test)                   |

### How the two tricky rows are reached

- **Sync progress** — sync is user-triggered only, and `start_sync` completes
  in the harness before anything is visible. The shim's
  `tauriMock.syncNeverCompletes` flag makes `start_sync` emit two
  `sync-progress` events (albums 120/500, then 240/500) and then never
  resolve, so the test drives the real user path — Ctrl+K → _Full resync_ —
  and asserts `Syncing albums…`, `240 of 500 albums`, `aria-valuenow="48"`
  and the Cancel control before photographing it.
- **Phone playback (vinyl, collapsed player)** — below 768px the layout swaps
  `<audio>` for `tauri-plugin-native-audio`, whose state arrives over a Tauri
  Channel. The shim registers that Channel
  (`plugin:native-audio|register_listener`) and pushes `{index, message}`
  frames on `set_source` / `play` / `pause` / `seek_to`; without it
  `isPlaying` stays false and every phone shot shows a paused player.

## Not verified in this environment

Each row states the exact blocker. None of these is claimed anywhere in the
documentation as done.

| §13 row                                                                 | Status                               | Exact blocker                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| ----------------------------------------------------------------------- | ------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Real Navidrome server: login, sync against live data, server errors     | **Not verified in this environment** | No live Navidrome/Subsonic server is reachable from CI; the e2e harness replaces all IPC and stubs all network traffic (the network policy fails any request that leaves the browser).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Real network loss / offline banner mid-download                         | **Not verified in this environment** | Offline is modelled by the mutation outbox unit tests (`src/lib/services/__tests__/offline-outbox.test.ts`); there is no global "offline banner" surface to photograph, and a real link drop cannot be produced inside the browser harness.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| MPRIS / OS media keys in a live session                                 | **Not verified in this environment** | Needs a running Linux desktop session (GNOME or KDE with a MPRIS player bus). CI is headless; procedure documented in ticket 21.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| Android build on a device/emulator                                      | **Not verified in this environment** | A physical device (Samsung SM-M526B, arm64-v8a, Android 13) was used manually on 2026-10-14 (debug APK installed, launched, real bundled-UI screenshot captured at `evidence/screenshots/app-android-device.png`) and again on 2026-10-16 for the engine bring-up: the NDK context is registered, `audio_engine_start` returns `{"sampleRate":44100,"channels":2}`, and a real 60 s FLAC fetched through the app's own minted URL from a live Navidrome over `adb reverse` plays, pauses (0 frames moved, proven by the platform's frame count) and resumes (tickets 59/60). **No asserted test covers on-device execution**, so per the sign-off rule this row stays unverified; `mobile.yml` produces advisory debug builds only, Android logins do not survive a restart (ticket 49) and background playback does not exist — the decision and the four criteria are in [ADR-0009](adr/0009-android-support-status.md). Runbook: `docs/operations/CI_AND_RELEASE.md` §7. |
| iOS build on a device                                                   | **Not verified in this environment** | No macOS runner with a signed device profile here; the iOS job is `continue-on-error`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Code-signed installers / updater delivery                               | **Not verified in this environment** | No signing credentials in this environment or in repository secrets, no updater keypair or `latest.json` endpoint (see `RELEASE.md`).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| Desktop window chrome (decorations, DPI scaling, system font rendering) | **Not verified in this environment** | Screenshots come from Chromium at a fixed viewport, not from a Tauri webview on a real desktop.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |

## Sign-off

Reality-checker pass over the rows above: **verified** means an assertion in
the named test passes in this repository today; **not verified** means the
documented blocker still stands. Screenshot files are produced by the command
at the top of this file and uploaded as the `evidence-screenshots` CI
artifact — no row is marked verified on the strength of a screenshot alone.

> **SIGNED.** The verified/unverified split is honest. All 21 verified rows are
> anchored on real, titled assertions in `public-screens.spec.ts`,
> `authenticated-screens.spec.ts`, or `evidence.spec.ts` (verified by grep/read,
> including the sync-progress values `240 of 500` / `aria-valuenow=48` and the
> queue `Show queue` interaction), and the 48 screenshot names they reference
> reconcile exactly to the capture calls. The files themselves are gitignored and
> therefore absent from a clean checkout — run the regeneration command above to
> produce them under `evidence/screenshots/`. All seven "not verified" blockers
> are corroborated by the repo and no e2e test covers any of them.
> `docs-claims.test.ts` FORBIDDEN/REQUIRED lists durably guard every honesty
> claim the matrix asserts.
>
> — TestingRealityChecker, 2026-10-14; evidence-set note revised 2026-10-24
> (screenshots are generated, not committed) + `tests/e2e/{evidence,public-screens,authenticated-screens}.spec.ts`
