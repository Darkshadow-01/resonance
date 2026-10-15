# Resonance — Premium Completion Backlog

**Base:** `master` @ `9d83dd3` + 165-file uncommitted working diff.
**Measured baseline (2026-10-03):** Vitest `71 files / 991 tests` PASS · Rust `cargo test --all` `268 passed` PASS.
**Source findings:** brief items 1–46, reconfirmed against working-tree code before writing each ticket.
**Prior checklist:** `.scratch/premium-release-checklist.md` (findings P0-1…P2-4) — subsumed here where still open.

Status legend: `open` · `claimed` · `resolved` · `deferred` (with reason).

## Priority classification (from brief)

- **P0** — security, credential exposure, data corruption/loss, trapped UI, OOM/unbounded queries, broken playback, false privacy claims.
- **P1** — sync performance, queue isolation, MPRIS, prefetch, virtualization, accessibility, sort/filter, command palette.
- **P2** — premium vinyl treatment, discovery surfaces, diagnostics, visual polish.

## Dependency graph (waves)

```
Wave A (parallel, no shared files)
  01 stream-protocol      (SEC: subsonic_client, lib.rs, player.svelte.ts, subsonic.ts)
  02 token-derive-rust    (SEC: auth.ts, login, new rust command)      ── blocks 01? no (separate)
  03 queue-isolation      (DB: db.rs, queue.rs, queue_manager)
  04 error-mapping        (SEC: subsonic_client.rs error table)
  05 raw-error-ui         (FE: SyncProgressBar, +page, toast audit)
  06 privacy-defaults     (PM/SEC: prefs.ts, landing copy, docs)
  07 cache-server-scope   (DB: download.rs, download_manager)
  08 csp-scoping          (SEC: tauri.conf.json, SECURITY.md)
  09 rate-limit-persist   (SEC: rate_limit.rs + SQLite)
  10 artifact-release     (PM: .gitignore, CI checksums, docs)
Wave B (after A)
  11 sync-batching        (DB: sync_engine.rs)
  12 indexes-pagination   (DB: db.rs, queries/*)
  13 async-ipc            (DB/ARCH: commands/*)
  14 cover-cache-lru      (DB: cover_cache.rs)
  15 downloads            (DB: download_manager.rs)
  16 search-paging        (DB: queries/search.rs)
  17 play-counts          (DB: db.rs, player, queries)
Wave C (after A)
  18 prefetch-crossfade   (PB: player.svelte.ts)
  19 playback-errors      (PB: player, audio_controller)
  20 format-raw-bitrate   (PB: player.svelte.ts)
  21 mpris-media-keys     (DESK: src-tauri new mpris.rs)
  22 audio-controllers    (PB: audio_controller.ts)
  23 global-error-hooks   (ARCH: app root, lib.rs panic hook)
Wave D (parallel, file-partitioned)
  24 ctas-tokens          (FE-VIS: design-tokens.css, app.css)
  25 routes-nowplaying    (FE-ROUTES: +layout, routes/now-playing, routes/queue)
  26 vinyl-treatment      (FE-VIS: FullPlayer, design-tokens)
  27 design-enforcement   (FE-VIS + lint: eslint.config.js, tokens)
  28 accessibility        (FE-ROUTES: TrackRow, AlbumCard, sliders, tablist, error)
  29 mobile-responsive    (FE-ROUTES: +layout, FullPlayer, BottomNav, playlist)
  30 virtualization       (FE-ROUTES: lists)
  31 sort-sql             (DB + FE: queries/*, sort service)
  32 command-palette-qa   (FE: CommandPalette — exists, verify + `?` overlay + README g→q)
  33 onboarding-copy      (PM/FE: landing, login, meta tags, logo)
Wave E
  34 discovery-surfaces   (FE: discovery.ts → UI)
  35 ratings              (FE+DB: setRating)
  36 smart-playlists      (FE+DB)
  37 legacy-lyrics        (FE+Rust)
  38 track-route-folders  (FE+Rust)
Wave F
  39 ci-gates             (CI: workflows, e2e job, audits)
  40 diagnostics-metrics  (ARCH: metrics, diagnostics panel, log export)
  41 docs-reconcile       (PM: README, SECURITY, PRIVACY, DESIGN, CHANGELOG)
```

## Backlog

Each row maps to a ticket file in `issues/`. Evidence column = what closes the ticket.

| Ticket | Brief items | P | Owner agent(s) | Files (primary) | Depends on | Evidence required |
|---|---|---|---|---|---|---|
| [01](issues/01-stream-protocol.md) | 2 | P0 | security-secrets-credential-engineer, engineering-identity-access-engineer | subsonic_client.rs, lib.rs, player.svelte.ts, subsonic.ts, coverart.ts | — | E2E: `<audio src>` has no `u`/`t`/`s`; seek/duration/retry tests |
| [02](issues/02-token-derive-rust.md) | 1, 3 | P0 | security-secrets-credential-engineer, engineering-identity-access-engineer | auth.ts, login/+page.svelte, new `derive_subsonic_token` | — | unit: password absent from FE state/logs; spark-md5 removed from package.json |
| [03](issues/03-queue-isolation.md) | 11 | P0 | engineering-database-optimizer, engineering-software-architect | db.rs migration, commands/queue.rs, queue_manager.ts | — | migration test: server A queue survives B save; cross-server test |
| [04](issues/04-error-mapping.md) | 6, 4 | P0 | security-appsec-engineer | subsonic_client.rs | — | unit tests for codes 0,2,3,4,5,6,7,8,9,10,11,16,17,18,19,20,21,22,23,29,30,40,41,42,43,44,47,50,51,60,70 from spec |
| [05](issues/05-raw-error-ui.md) | 7 | P0 | engineering-frontend-developer, security-ai-generated-code-auditor | SyncProgressBar, +page, all toast/error surfaces | — | unit: raw backend strings never rendered; grep audit |
| [06](issues/06-privacy-defaults.md) | 8, 9, 39b | P0 | engineering-privacy-engineer, product-manager | prefs.ts, login, Sidebar, PRIVACY.md, implementation-plan.md | — | tests: scrobble default OFF; requireHttps ON for public hosts; HTTP ack persisted |
| [07](issues/07-cache-server-scope.md) | 10, 12 | P0 | engineering-database-optimizer | download.rs, download_manager.rs, db.rs | 03 | test: clear A leaves B; secure_delete + VACUUM |
| [08](issues/08-csp-scoping.md) | 13 | P0 | security-architect | tauri.conf.json, SECURITY.md | — | csp test: media/img scoped to configured origin |
| [09](issues/09-rate-limit.md) | 5 | P0 | security-appsec-engineer | rate_limit.rs, db.rs | 12 | test: survives restart; exponential backoff |
| [10](issues/10-release-integrity.md) | 14 | P0 | security-architect, project-manager-senior | .gitignore, ci.yml, RELEASE.md | 39 | CI: sha256 checksums job; deferral documented |
| [11](issues/11-sync-batching.md) | 15, 16 | P1 | engineering-database-optimizer, specialized-workflow-architect | sync_engine.rs | — | test: bounded concurrency, batch commit, resume, cancellation, progress |
| [12](issues/12-indexes-pagination.md) | 17, 18 | P1 | engineering-database-optimizer | db.rs, queries/albums.rs | — | query plans before/after; LIMIT+keyset tests |
| [13](issues/13-async-ipc.md) | 19 | P1 | engineering-software-architect | commands/* | — | blocking cmds async; queue restore test |
| [14](issues/14-cover-cache.md) | 20 | P1 | engineering-database-optimizer | cover_cache.rs | — | hit/miss/eviction tests; no full scan |
| [15](issues/15-downloads.md) | 21 | P1 | engineering-database-optimizer, engineering-frontend-developer | download_manager.rs, downloads route | — | resume/TTL/cap/parallel/throttle tests; UI rows |
| [16](issues/16-search-paging.md) | 22 | P1 | engineering-database-optimizer | queries/search.rs, search route | 12 | paging + ranking tests; year column |
| [17](issues/17-play-counts.md) | 23 | P1 | engineering-software-architect, engineering-frontend-developer | db.rs, player, queries | 13 | local history offline test |
| [18](issues/18-prefetch-crossfade.md) | 24, 29 | P1 | engineering-frontend-developer, engineering-software-architect | player.svelte.ts | 01 | prefetch test; crossfade failure recovery test |
| [19](issues/19-playback-errors.md) | 25 | P1 | engineering-frontend-developer | player, audio_controller | 04, 18 | classification tests per cause |
| [20](issues/20-bitrate-format.md) | 26 | P1 | engineering-software-architect | player.svelte.ts | 01 | procedure doc + unit for param exclusivity |
| [21](issues/21-mpris-mediakeys.md) | 27 | P1 | engineering-desktop-app-engineer | src-tauri (new mpris.rs), Cargo.toml | — | compile + unit; manual GNOME procedure documented |
| [22](issues/22-audio-controllers.md) | 28 | P1 | engineering-frontend-developer, engineering-desktop-app-engineer | audio_controller.ts | — | unit: setVolume/setPlaybackRate not no-op |
| [23](issues/23-global-error-hooks.md) | 46a | P1 | engineering-software-architect | app root, lib.rs | 05 | unhandledrejection + onerror tests; panic hook |
| [24](issues/24-ctas-tokens.md) | 30 | P0 | engineering-frontend-developer | design-tokens.css, app.css | — | contrast tests: CTA visible, WCAG AA |
| [25](issues/25-routes-nowplaying.md) | 31 | P1 | engineering-frontend-developer, specialized-workflow-architect | +layout.svelte, routes/now-playing, routes/queue | — | route + Back + deep-link + focus tests |
| [26](issues/26-vinyl.md) | 32 | P2 | engineering-frontend-developer, product-manager | FullPlayer, design-tokens, settings | 25 | reduced-motion test; rotation state test |
| [27](issues/27-design-enforcement.md) | 33 | P1 | engineering-frontend-developer | eslint.config.js, app.css, components | 24 | ESLint rules green; token usage audit |
| [28](issues/28-accessibility.md) | 34 | P0 | engineering-frontend-developer, testing-reality-checker | TrackRow, AlbumCard, sliders, tablist, +error, playlist | 24 | per-component a11y tests |
| [29](issues/29-mobile.md) | 35 | P0 | engineering-frontend-developer, engineering-desktop-app-engineer | +layout, FullPlayer, BottomNav, playlist | 25 | reactive isMobile test; 390px test |
| [30](issues/30-virtualization.md) | 36 | P1 | engineering-frontend-developer | routes + VirtualList | 25 | virtualization used in 6+ lists; scroll restore |
| [31](issues/31-sort-sql.md) | 37 | P1 | engineering-database-optimizer, engineering-frontend-developer | queries/*, sort service | 12 | SQL sort params + prefs tests |
| [32](issues/32-palette-shortcuts.md) | 38 | P1 | engineering-frontend-developer | CommandPalette (exists), README | 25 | `?` overlay test; README g→q corrected |
| [33](issues/33-onboarding-copy.md) | 39 | P1 | product-manager, engineering-frontend-developer | landing, login, app.html, meta | 06 | copy tests; meta tags present |
| [34](issues/34-discovery.md) | 40 | P2 | engineering-software-architect, product-manager | discovery.ts → UI surfaces | 25 | server-backed surfacing tests |
| [35](issues/35-ratings.md) | 41 | P2 | engineering-frontend-developer | TrackRow, outbox | 12 | setRating + outbox test |
| [36](issues/36-smart-playlists.md) | 42 | P2 | engineering-software-architect | playlists queries + route | 34 | unsupported-server degradation test |
| [37](issues/37-lyrics.md) | 43 | P2 | engineering-software-architect | subsonic_client, player lyrics | 04 | legacy getLyrics test |
| [38](issues/38-track-route-folders.md) | 44 | P2 | engineering-software-architect | routes/track, musicFolderId | 12 | deep-link test; folder selector test |
| [39](issues/39-ci-gates.md) | 45 | P1 | testing-test-automation-engineer | .github/workflows | all | required checks on PR; e2e job |
| [40](issues/40-diagnostics.md) | 46 | P2 | engineering-software-architect, product-manager | metrics, diagnostics panel | 23 | local metrics + export test |
| [41](issues/41-docs-reconcile.md) | 41 (docs) | P0 | testing-reality-checker, product-manager | README, SECURITY, PRIVACY, DESIGN, CHANGELOG | all | claims match shipped behavior |

## Decisions so far

- **2026-10-03** — Reconfirmed against working tree: `spark-md5` live at `auth.ts:48`; no `stream://`; `queue_state` still `id INTEGER PRIMARY KEY CHECK (id = 1)` at `db.rs:128`; error code 40 still mapped to "Session expired" at `subsonic_client.rs:67,87`; raw `syncProgress.error` at `SyncProgressBar.svelte:125` and `syncError` at `+page.svelte:509`; scrobble default ON (`prefs.ts:73-75`); requireHttps default OFF (`prefs.ts:130-133`); CSP `media-src http: https: blob:` + `img-src … http: https: …` unrestricted; rate limiter in-memory only (`rate_limit.rs`); `clear_cache` unscoped (`download.rs:33`); `format=raw` hardcoded with `maxBitRate` (`player.svelte.ts:85-86`); `isMobile` set once in `onMount` (`+layout.svelte:116`); no MPRIS crate; required composite indexes absent (`db.rs:164-181`).
- **2026-10-03** — Already fixed in working tree (do not redo): `run_delta_sync` wired as default sync command (`sync.ts:112`); CommandPalette component + tests exist; VirtualList exists; sort/prefs services exist; discovery service exists; InsecureHttpWarning component exists; `aurora-debug.apk` removed; 4 of 6 requested indexes partial (`idx_albums_server_created`, `idx_albums_server_artist`, `idx_tracks_server_album`).
- **2026-10-03** — **06 resolved.** Scrobble default now OFF, Require HTTPS default ON (public hosts only); host classification + login policy extracted to `src/lib/utils/hostClass.ts`; cleartext ack stays one keychain flag per server, read via `auth.hasInsecureAck` (fails closed) and revoked via `setInsecureAck` from Settings → Security. Gates: vitest 77/1066 PASS, eslint 0 errors, svelte-check 0 errors. Full evidence in `issues/06-privacy-defaults.md#answer`. The claim this note
once listed as still open — `docs/app-flow.html:307` "Opt-in/out of crash
reporting" — is gone; re-verified 2026-10-14 (grep finds only
`app-flow.html:362`, which states the opposite: "no telemetry, analytics, or
crash reporting of any kind").

- **2026-10-04** — **33 resolved.** Once-only orientation card on the home discover tab (`resonance.orientation_seen`, written when the card is *shown*, not on dismiss); jargon sweep (MD5 token / keyring / Secret Service / OpenSubsonic extension / Navidrome sync lines → plain words); one term **Favorites** (headers, empty state, sort labels incl. `Date added to Favorites`); new `BrandMark.svelte` + `static/mark.svg` favicon, brand-guidelines §3 rewritten; `app.html` gains description / theme-color `#141210` / OG tags. Gates: vitest **88/1154 PASS**, eslint **0 errors**, svelte-check **0 errors**. Evidence: `issues/33-onboarding-copy.md#answer`. Ticket **16**'s frontend half also shipped (per-section `Load more`, `searchLocal({section,limit,offset})` merge, track year via `showYear`); its Rust ranking/paging half stays with the database agent, so 16 stays open.

- **2026-10-15** — **slice 11: clean-room design recon (replica-recon)** — direction-finding for the overhaul; patterns only, no assets/copy/code (the 7 reference captures stay gitignored in `replica/screens/` — `.gitignore:39`). Public sources: MD Vinyl (App Store stills + Play page) and Apple Music Web (light `new-full/mid1/mid2`, dark `top/mid`). Deliverables: `replica/recon.md` (143 lines — 5 reference screens, 7 Resonance surfaces, observed tokens, 12 borrowable patterns) + `replica/features.csv` (19 rows: 7 must / 5 should / 4 could / 3 skip). Translated through canon per the taste skill: Apple Music's depth reads as surface-ladder + shadow (glassmorphism stays banned), amber stays the single accent (no borrowed red). Commit 95136e8: 3 files, 167 insertions, prettier clean.
- **2026-10-15** — **slice 12a: the overlap audit + fix** (user report: "ui looks ai slop and it is overlapping at some places"). Re-audited every "Measured, not fixed" claim in DESIGN.md §5 against the code **before believing any of them** — two were stale (FullPlayer has chevron+swipe+Escape dismiss; P0-8 already `display`-gates hover controls per pointer, downloads/queue carry `[@media(hover:none)]:opacity-100`), two were real. (1) **Row collapse**: P0-7's shipped fix was measured wrong — its comment called the 82px *column* the title, but art(36)+gap(12) left **34px of text** (probe: `titleWidth 34`), and album/artist/search rows never got the fix at all (~29px, per design-brief §11 + `album-phone.png`). Generalized: `app.css` media-scopes the 3-col template onto the **base** `.track-row-grid` (unlayered block after the layers — beats `px-4`, header+rows switch together, desktop literal still pinned), Duration → subtitle, album header Time+spacer hide via `.track-row-time` (else the 4th cell re-flows into a phantom row). Playlist cluster `hidden md:flex`; reorder+remove fold into the row's ⋯ via new `TrackRow` `menuActions: Snippet<[() => void]>` (close-first contract) — `.track-row-menu-item` promoted to app.css components layer (scoped hashes can't cross components). **Caught en route:** (a) the sub-duration rules' source order hid `· 5:12` on every phone row (base `display:none` after the media block wins the tie — tests only checked `textContent`); (b) fine-pointer <768 would have had NO reorder at all (cluster hidden + ⋯ hidden by the fine-pointer gate) → below md the ⋯ is now the one persistent cluster on every pointer (`.track-row-grid .overflow-toggle`/`.row-actions` scoped rules). (2) **Search clear**: native cancel suppressed, no replacement → `Clear query` swaps into the palette chip's slot while typing (refocus input); named distinctly from the empty-state's "Clear search" CTA (accessible-name collision caught in review). Probed at 390×844: header/rows both `24px 178px 76px`, titles full, cluster `display:none`, ⋯ `flex` — evidence `evidence/screenshots/{playlist,album}-phone-rowgrid-fixed.png`. **Gates:** svelte-check 0/0, eslint clean, prettier clean, vitest **1498/1498** (+12 tests: menu injection ×3, playlist fold ×4, search clear ×2, mobile-grid contracts ×3). Docs: DESIGN.md §5 closed, design-brief §11 dated addendum, CHANGELOG ×3. Stale `tests/e2e/tmp-grid-probe.spec.ts` removed after capture.

- **2026-10-15** — **slice 12b: close the overlap sweep honestly.** Continuing the phone-screenshot sweep (search/playlists/downloads/artist) after 12a. **Two claimed defects did not survive verification** — worth recording as process: (a) "downloads storage card truncates `3,296…`" — no storage card exists on downloads-phone.png at all (page = header stats + DOWNLOADED list, clean); (b) "artist album titles truncate to `Slow…`" — the artist page has no track rows (hero + Albums only) and both card titles ("Tidal Rooms", "Glass Hours") render in full with normal subtitle ellipsis. Both claims came from whole-image reads; crop-and-zoom at 3× disproved them. **Lesson: measure crops before writing code — confabulated defects cost probe runs.** (c) Search "Pie…/Neo…" truncation: REAL, confirmed in the Tracks section crop — and already fixed by 12a (same TrackRow base grid; probe measured titleWidth 34 → 94). Evidence screenshots are stale until the next full e2e run. **Real find: playlist card meta orphan** — "3" / "tracks" split across lines at 390px because the comment span's `truncate` keeps full `min-width:auto` as a flex item and outbids the count span → count collapses to min-content. Fix: `shrink-0 whitespace-nowrap` on count/separators/duration, `min-w-0` on the comment (only it gives). Playwright probe: count 62×18px at 18px line-height (one line), comment truncates at 92px — `probe-playlists` screenshot clean. Contract test pins the classes (jsdom has no layout). **Left as-is:** the HTTP badge floats over a row's star button on insecure-HTTP sessions (only visible in the http:// fixture) — P0-4's placement contract is "persistent visible signal", so repositioning is its own decision, not this slice's. **Gates:** svelte-check 0/0, eslint, prettier, vitest **1499/1499** (+1 test). Temporary probe specs deleted after capture.

- **2026-10-15** — **slice 13: landing motion (user ask).** Tool decision first: `motion-svelte` (the user's pick, made when the only alternative seemed to be React-only Framer Motion) verified as peer-svelte ^5 BUT self-described "experimental", v0.0.1, last published 2024-11-25, wrapping the full Motion runtime for fades — rejected under the pre-agreed verify→fallback rule AND the loaded `animate` skill's rule 5 ("don't install a motion library for a fade"; Motion is only for springs/layout/exits/gestures — the landing has none). Fallback shipped: app.css `.scroll-reveal` (armed → `.is-visible`, 260ms slow-token + `--ease-out`) + `Landing.svelte`'s `reveal` action (IntersectionObserver, once, rootMargin -100px; **arms only when IO exists** — jsdom/no-JS stay fully visible, a hard requirement since armed sections would otherwise be unreachable content). Hero: the wrapper's single-unit `animate-fade-in` split into per-child `stagger-1…5` + mock `stagger-6` — the exact house pattern home shelves already use (`+page.svelte:873+`). No ambient loops (§6), no inline styles (T27 count untouched), raw ms stays animation-only (enforcement test). **Probe lessons** (both were probe bugs, not app bugs — recorded because they cost runs): (1) the app shell scrolls `<main id="main-content">` (`+layout.svelte:169-178` overflow-hidden shell) — `window.scrollTo` is a silent no-op here and the finder must query all elements, not just `div`; (2) an IO stub sharing one `callback` var across instances holds only the LAST observer's closure — pair callback-per-node or you fire the wrong section's reveal. Browser-verified 390×844: armed on load, all six sections visible at opacity 1 after scroll; reduced-motion: all opacity 1 at 0.01ms duration; capture `evidence/screenshots/landing-phone-revealed.png`. E2e regression green (navigation-layout + home-player + evidence landing, 5 tests). **Gates:** svelte-check 0/0, eslint, prettier, vitest **1502/1502** (+3 tests). Probe spec deleted after capture.

- **2026-10-15** — **slice 14: "This format isn't supported — skipping Test Song" (live user report).** Diagnosis trail: the copy came from `playback_errors.ts` `unsupported` via `player.svelte.ts` `failCurrentTrack` — media code 4 → `unsupported` → non-retryable → skip. Evidence exonerated the codec (Test Song is FLAC; `gst-inspect` shows `flacdec` rank-primary and `souphttpsrc` present) and convicted the network (Navidrome container "Up 9 minutes" — it had been restarting; the dev log holds exactly two `Network error: Connection failed` sync warnings inside that window, none since). **Root cause: WebKitGTK maps a stream fetch that never produced bytes onto MEDIA_ERR_SRC_NOT_SUPPORTED — the same code as a real decode failure** — so an outage claimed to be a format problem and skipped the track, breaking the `unreachable` contract ("don't skip, don't lose the queue"). Fix: `HtmlAudioController.onError` probes the stream URL on code 4 (`fetch` HEAD, `mode:'no-cors'`, `AbortSignal.timeout(3000)`); no answer → synthetic `'Stream unreachable'` → classifier `unreachable` (retryable, queue holds); any HTTP answer → original `'Media error 4'` → `unsupported` stays honest. The no-cors response is opaque — status is unreadable by design, so **residual ambiguity is documented**: 401/404 answers still read as `unsupported` from the webview alone; a Rust-side HEAD probe with real status is the follow-up IF that ambiguity ever hurts. Code 3 (DECODE) untouched — bytes were delivered and failed. **Fog:** `tracks` contains Test Song TWICE (identical title+path rows) — possible double-sync artifact, not investigated here. Found while the dev server was running (HMR applied the fix live; user can retry immediately). **Gates:** svelte-check 0/0, eslint, prettier, vitest **1506/1506** (+4 tests).

## Fog

- `format=raw` vs `maxBitRate` needs a live Navidrome to verify transcode behavior — mark procedure-verified vs env-not-verified.
- MPRIS/manual media keys need a Linux desktop session — unit-test the D-Bus payload construction only.
- Whether Navidrome `getAlbumList2` covers all detail needs of sync batching — inspect client first.

## Later slices (2026-10-13/14, post-backlog hardening)

- **2026-10-13** — **45 resolved.** `docs/evidence-matrix.md` maps every reachable §13 row to its asserting test or an exact blocker; Reality Checker **SIGNED** it. New evidence (sync-in-flight via `syncNeverCompletes` shim flag, phone collapsed player via a modelled native-audio state Channel, 768/1024 landing breakpoints) → 48 PNGs, uploaded as CI artifact `evidence-screenshots`. Product bug found en route: SvelteKit `reset_focus` undoes mount-time search focus — fixed in page (defer one macrotask + body guard), test kept strict.
- **2026-10-14** — **46 resolved.** `addStateListener`'s runtime returns a `PluginListener` (`.unregister()`), not the `.d.ts`-declared function; second `setSrc` threw on every phone track change. Handle normalized at assignment; `dispose()` added and called from `setController` so 768px crossings stop accumulating handlers; mocks return the runtime shape. Mutation-verified (reverting the fix fails 3 new tests).
- **2026-10-14** — **isolate:false measured, NOT adopted.** Full vitest 7m30s → 1m50s, but 99 tests in 12 files fail from shared module state. The speed is real; the failures are real. Do not re-enable without fixing those 12 files (candidate for a future slice, not this one).
- **2026-10-14** — **slice 8: isolate:false ADOPTED** (supersedes the rejection above — the "12 files" framing was wrong; the failures were two *systemic* leak classes, not 12 buggy files, so nothing was fixed per file). **Root causes, both fixed centrally in `vitest-setup.js`:** (1) with the module cache shared, a SUT first evaluated under file A keeps A's mock bindings — `discovery.ts` was frozen to `play_stats.test.ts`'s `invoke` because `play_stats.ts → ./discovery`; `afterEach(vi.resetModules)` now rebinds each file to its own factories (a top-level `resetModules` does NOT work — setup runs once per worker). (2) `Object.defineProperty(document,'activeElement',{value})` shadows the prototype getter `focus()` is read through, breaking every later focus/keyboard test in the worker (`TrackRow`, `keyboardShortcuts` were the sources) — afterEach deletes the own property, `typeof document`-guarded for node-env files (unguarded = 841 failures, the guard is load-bearing). **Harness:** `vitest run --no-file-parallelism` forces all pairs into one worker → deterministic failure surface (baseline 251/32 files → 0 after fixes); parallel scheduling only samples subsets (52/7 one run, 99/12 another), which is why observed "12 files" shifted. **Gates:** single-worker 1486/1486 · parallel 1486/1486 at 2m44s · coverage 85.95/80.34/84.06/88.84 above ratchet floors · format/lint/check 0. ESLint: `vitest-setup.js` needed a `document` global override (targeted, not for all `*.js`).
- **2026-10-14** — All 46 tickets resolved. Remaining verifications are environment-blocked (see Fog + evidence matrix "Not verified" rows): navidrome binary, Android toolchain, signing credentials, desktop webview chrome.
- **2026-10-14** — **slice 9: first physical-device run (Samsung SM-M526B, API 33)** — three real bugs found and fixed, runbook documented. (1) `mpris.rs` gated `use serde::Serialize` to Linux while `RepeatMode` derives it unconditionally → every non-Linux target failed (`cannot find derive macro Serialize`); iOS CI hides this via `continue-on-error`. Import un-gated. (2) `src-tauri/Cargo.toml` lacked the template's `[features] custom-protocol = ["tauri/custom-protocol"]` → `cfg(dev)=true` in EVERY profile: `tauri build` desktop releases and `mobile.yml` artifacts loaded a dev server instead of bundled assets; Android webviews got `ERR_CONNECTION_REFUSED` on `tauri.localhost`. Proof: cargo build dir `output` shows `cargo:dev=false` + `custom-protocol` in `checked_features`. (3) Dev mode is unusable on this machine (tauri-cli rewrites `devUrl` to the LAN IP; `TAURI_DEV_HOST` is an output not an input — verified via `/proc/<pid>/environ`; firewalld drops all inbound from the phone) → asset-bundled `tauri android build --debug -t universal` is the working path, documented as `CI_AND_RELEASE.md` §7 (incl. `adb reverse tcp:4533` Navidrome tunnel + on-device nc gotcha). Device evidence: bundled real UI screenshot, live Navidrome round-trip (error 40 traced to a keyboard trailing space → login form now trims URL/username, never password; 24/24 tests). **OPEN:** secure-storage Android keychain init fails (`system keychain could not be written`) → session-only logins on Android until the plugin's Android backend is investigated — future ticket. **OPEN:** successful on-device login + library load not yet observed (pending manual login with the trimmed username).
- **2026-10-15** — **slice 10: sync deletion reconciliation** (user report: "shows music I deleted long ago"; root cause: sync only ever upserts — zero production `DELETE`s). Four fixes in `sync_engine.rs`: (1) full sync set-diffs the complete artist/album sets it already fetches (`reconcile_set` → `json_each` NOT-IN, same transaction as the phase; FK `ON DELETE CASCADE` cleans children; **empty complete fetch refuses to delete** + warns — play stats ride these rows, wiping is *Delete All Data*); (2) `track_candidates` `<` → `<>` so shrunk/emptied albums refetch, and `write_tracks` set-diffs each successfully fetched album's track list (**`album_id` scope is load-bearing** — a first draft without it let every batch wipe sibling albums' tracks; caught by the bulk tests, 1 track survived of 500); (3) playlist set-diff in `sync_playlists`, unguarded on purpose (100% server-owned rows) and based on the *complete* getPlaylists set — failed per-playlist fetches keep cache; (4) delta can't learn deletions (`ifModifiedSince` = subset), so `delta_sync` delegates to the full pipeline when marker `last_full_sync_ts` is >7d old or absent (same shape as the no-baseline guard; absent = pre-upgrade install → one immediate full resync, which heals the reported symptom on next Sync). Seeds: `seed_baseline` + the commands cancellation test write a far-future marker so existing tests stay on the delta path. **Gates:** cargo fmt/clippy/test 484/484 (+9 new tests covering: full deletes, empty-fetch guard, shrunk album, emptied album, subset-index no-delete, missing-marker delegation, fresh-marker delta, playlist drop via delta, failed playlist fetch keeps).
