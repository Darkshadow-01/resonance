# Changelog

All notable changes to Resonance are documented here.

## [Unreleased]

### Added

- **Evaluation harness (slice 17)**: `npm run eval` measures and compares against a committed baseline; `npm run eval:update` rewrites it. Eval cases live in `src-tauri/src/eval.rs` as ordinary `cargo test` cases (so they cannot rot) and print `EVAL {json}` lines that `scripts/eval/run.mjs` parses. First metric set is **library scale** over a synthetic 50,000-track / 2,000-album / 300-artist library: seed cost, store size (`page_size × page_count`), a 50-row albums page, a 50-row artists page, and an FTS5 search that must find its own seeded row. Timings are the median of 21 runs; a metric worse than baseline by >25 % (40 % for seed, 5 % for store size) fails the run. `docs/eval.md` holds the metric registry and the rules — including the metrics that are **declared but not yet implemented** (`app.launch_ms`, `library.first_paint_ms`, `library.scroll_fps`, `app.rss_mb`, `audio.gapless_gap_ms`, `audio.stream_start_ms`, `audio.eq_cpu_pct`), each named with the slice that makes it meaningful. Baseline recorded: 3.4 s seed, 32.1 MB store, 0.50 ms albums page, 0.06 ms artists page, 16.1 ms search.

- **Track A architecture decisions (slice 16)**: three ADRs under `docs/adr/`. **ADR-0005 — native Rust audio core**: one engine (`symphonia` decode, `cpal` output, own biquads/ReplayGain/crossfade, `rubato` resample) replacing the webview `<audio>` element on desktop and the third-party mobile plugin, behind the **unchanged** `AudioController` seam — so gapless, crossfade, 10-band EQ, ReplayGain and truthful error handling become ours instead of the desktop's, and codec support stops depending on the user's GStreamer install. All deps MIT/Apache-2.0 (F-Droid-clean). **ADR-0006 — Android playback**: a Media3 `MediaSessionService` whose `Player` is a thin adapter over the Rust core, plus an in-repo `AppWidgetProvider` (2–3 sizes, one amber canon) and the standard foreground-service permission recipe — and explicitly none of the AD_ID / Billing / Firebase / AppsFlyer SDKs the reference APK ships. **ADR-0007 — design canon v3**: keep amber, the surface ladder, the no-glassmorphism rule and the audited contrast ratchets; add an accent system (contrast-checked, amber default), named vinyl motion tokens (`spin-fast`/`spin-slow`/`wobble`, CSS-only, reduced-motion gated), configurable Home/player surfaces with shipped defaults, the widget spec, and the "state the limit" copy rule.

- **60-day Track A recon (slice 15)**: three clean-room reference recons plus the competitive framework. `replica/navibeat.md` — the feature-maximal client (five Apple apps plus Linux/Windows, **three codebases**, its-own-Java+VLC on Linux, Rockbox sync, Library Doctor write-back, UPnP casting, karaoke lyrics, 12 languages). `replica/ampsonic.md` — the *speed* client (local index, pin/hide Home, configurable player buttons, gapless/crossfade/ReplayGain/EQ detail, honest "what breaks over AirPlay" limits). `replica/mdvinyl-android.md` — read-only APK inventory: Kotlin+Compose, minSdk 26 / target 35, **two widget families across 11 sizes** each with a premium-hint variant, a platter/tonearm motion vocabulary (`anim_vinyl_rotate`, `anim_rotate_eccentric_*`), and the AppsFlyer / Firebase Crashlytics / RevenueCat / Play Billing SDKs we deliberately do not ship. `docs/competitive/README.md` scores Resonance against the arena (Android + Linux) of the **102 directory apps** on 14 criteria, criteria-first and evidence-only, with the full inventory as an appendix.

- **Multi-server data isolation (P0)**: every local DB row carries a `server_id` (derived as `serverUrl::username`, lowercased); all reads/writes, FTS search, scrobble flush, downloads, queue restore, and star updates are scoped to the active server. Legacy single-server databases are migrated in place (table rebuild + composite PKs/FKs) and un-scoped rows are adopted by the first server activated after upgrade.
- **Durable offline outbox**: star toggles and playlist edits that fail (offline) are persisted to the `offline_mutations` SQLite table together with the local library change in one transaction, so they survive app restart. Rows are scoped per server; flush runs on app start/login, server switch, network regain, and tab visibility, replaying FIFO with attempt backoff (30 s for the first attempts, 5 min later, dropped after 5 attempts). Server rejections (deleted playlist, refused request) drop immediately; rows are cleared for the outgoing server on switch/logout/remove-active and by Delete All Data.
- **Offline playlist mutation queue**: playlist create/rename/delete/add/remove/reorder calls that fail (offline) are queued in the outbox and replayed in order on reconnect. Flush probes the playlist on the server first; if it diverged from the snapshot taken at load (another client changed it while offline), queued changes for that playlist are discarded with a toast instead of clobbering the server. Success toasts only fire for server-confirmed changes.
- Settings → Storage → **Delete All Data**: wipes local library DB, queue, pending scrobbles, downloads, cover cache, saved servers (keychain), and preferences, then signs out.
- **Require HTTPS** preference (Settings → Security): blocks HTTP login to public hosts when enabled (now the default — see Changed).
- **Playlist CRUD** against the server: create, rename, delete playlists; add/remove tracks (UI on playlists list, playlist detail, and TrackRow context menu).
- **Playlist reorder**: up/down controls on playlist detail; server `updatePlaylist` clear+append; local positions rewritten.
- **`getStarred2` sync**: server-side favorites reconcile into local `starred` flags during full sync, delta sync, and light home load (`refresh_starred` command) — non-fatal on failure.
- **Artist pagination**: `get_all_artists` with `limit`/`offset` (matches album pagination).
- OpenSubsonic **`getOpenSubsonicExtensions`** discovery (IPC command + frontend wrapper).
- **OpenSubsonic capability detection**: extensions probed once per active server; lyrics button hidden without `songLyrics`; ReplayGain setting gated on `replayGain` extension (message shown when unsupported).
- **Home play-history shelves**: server `getAlbumList2` `type=recent` (**Recently Played**) and `type=frequent` (**Most Played**); non-fatal when offline (shelves hidden).
- **`getAlbumList2` type allowlist**: client accepts `recent`/`frequent`/`random`/`starred`/… with fallback to `newest` on unknown values.
- **Artist bio** via `getArtistInfo2` on artist page (HTML stripped to plain text; non-fatal when server unsupported); prefers server artist image when present.
- **Album by id**: local `get_album_by_id` (no full-library scan); server `getAlbum` fallback when album missing from local DB or tracks empty.
- Filesystem permissions tightened to `0600`/`0700` for DB, downloads, and cover cache.
- **Credential-free playback protocol (P0)**: audio plays through the `stream://` custom protocol and covers through `cover://` — Rust mints the authenticated Subsonic URL at play time, so `u`/`t`/`s` never appear in a media URL, the DOM, or the persisted queue — the salt/token pair itself lives in JS memory only for the session and in the OS keychain at rest. CSP `media-src`/`img-src` are narrowed to `self`, `data:`, `stream:`, `cover:` (no remote `http(s)` media loads at all). The native mobile player alone asks Rust to mint a signed URL via `mint_stream_url`.
- **Server-provided artist images**: external (e.g. last.fm) image URLs are fetched through the SSRF-hardened `cover://localhost/remote?url=…` proxy (http/https only, configured-server host or public IP, redirects off, image sniffing, brief in-memory cache) with cover-art/letter fallbacks on failure.
- **Rust-side Subsonic token derivation**: `derive_subsonic_token` computes the MD5 token in Rust; the frontend keeps only the password and a rejection-sampled **16-character salt** in memory, and the `spark-md5` dependency is removed.
- **Full Subsonic error-code mapping**: every spec error code maps to a stable user-facing message (code 40 → "Wrong username or password."); raw `server_msg` and backend strings never reach toasts, the sync bar, or the console (auth params are redacted first).
- **Persisted login rate limiting**: failure/lockout state lives in SQLite `rate_limit_state` with exponential backoff (30 s doubling to a 15-minute cap) — it survives application restarts (in-memory fallback only if the table can't be opened).
- **Sync batching with resume and cancellation**: albums commit in bounded transactions with resume checkpoints written inside each batch, cooperative cancellation (`Sync cancelled`), a floor between batch commits, and progress that doesn't restart from zero.
- **Server-scoped composite indexes and pagination**: per-server covering indexes plus `LIMIT`/`OFFSET` (keyset where applicable) query paths; album/track/search listings no longer scan whole tables.
- **Async IPC**: blocking Tauri commands moved to `async fn` so queue restore, library queries, and sync progress can't freeze the UI thread.
- **Cover-cache LRU**: on-disk cover cache capped at **100 MB** with LRU eviction (refetch-on-evict, no directory rescans; victim deletion stays authoritative).
- **Download manager upgrades**: HTTP resume for partials, ≥2-way parallel album downloads, throttled progress events, a retention TTL sweep (default **30 days**, configurable, runs at startup and every 6 h), and a configurable global size cap (default 5 GB) that evicts immediately when lowered.
- **Local play counts**: `play_count`/`last_played_at` tracked in SQLite (offline-safe) and used by history shelves and sort orders.
- **Prefetch and crossfade**: the next track is prefetched during playback; desktop gets equal-power crossfade via a secondary `<audio>` element, honoring `prefers-reduced-motion` and blocking retry spam after a failed fade (crossfade is desktop-only).
- **Format/bitrate exclusivity**: original quality sends `format=raw` alone, capped quality sends `maxBitRate=N` alone — never both (a server receiving `format=raw` ignores `maxBitRate`).
- **MPRIS desktop integration**: `org.mpris.MediaPlayer2.Resonance` service (play/pause/next/previous, seek, position, metadata, track list) via the `mpris-server` crate — unit-tested; **manual GNOME/KDE session verification pending**.
- **Audio controllers**: `AudioController` interface with `HtmlAudioController` (webview `<audio>`) and `NativeAudioController` (native-audio plugin) implementations; `setVolume`/`setPlaybackRate` are real on both, not no-ops.
- **Full-screen Now Playing and Queue routes**: `/now-playing` and `/queue` with Back affordances, deep links, and focus management.
- **Vinyl mode**: opt-in full-player spinning-sleeve treatment (reduced-motion aware, hidden without album art).
- **Design enforcement**: ESLint rules `design/no-raw-hex`, `design/no-transition-all`, `redact/no-raw-error-text`, plus contrast/token/inline-style ratchet tests that fail CI on regressions.
- **Accessibility pass**: per-component a11y tests for TrackRow, AlbumCard, sliders, tablist, error surface, and playlist controls (labels, roles, keyboard paths).
- **Responsive mobile layout**: reactive `isMobile` (re-evaluated on resize, not once at mount), bottom navigation dock, mobile FullPlayer controls, and 390 px layout tests.
- **Virtualized lists**: `VirtualList` used at 12 render sites across 6 surfaces (home x5, search x3, album, artist, playlist, downloads) with scroll-position restore.
- **SQL-side sorting**: sort keys pushed into `ORDER BY` via an allowlist (with per-section sort preferences persisted) instead of sorting whole result sets in JS.
- **Command palette and shortcut overlay**: verified `Ctrl/⌘K` palette plus a `?` keyboard-shortcut overlay; README sequence shortcuts (`g→l`, `g→q`) match the implementation.
- **Onboarding copy**: once-only orientation card on the home discover tab, jargon sweep (no MD5/keyring/OpenSubsonic jargon in first-run copy), single term **Favorites** across headers/empty states/sort labels, new `BrandMark` logo + favicon, and `app.html` description/theme-color/OG tags.
- **Discovery surfaces**: **Top Songs**, **Recently Played**, **Most Played**, **Random From Your Library** shelves, and a "Shuffle something" action (server-backed, hidden when unavailable).
- **Star ratings**: 0–5 stars from the track-row menu, persisted locally, queued offline in the outbox, and synced to the server.
- **Smart playlists**: server-owned playlists badged in the list, with graceful degradation (no badge) on servers that don't report them.
- **Lyrics**: OpenSubsonic `getLyricsBySongId` with a legacy `getLyrics` (artist/title) fallback, surfaced in the full player and hidden when the server supports neither.
- **Track detail route and music folders**: `/track/[id]` deep link backed by `getSong`, plus a per-server music-folder selector (`getMusicFolders`/`setMusicFolder`) applied to sync and browsing.
- **Diagnostics**: hidden `/diagnostics` page (reachable only via the command palette) with process-local performance metrics, the sanitized webview error log, and a JSON export — no network, no telemetry.
- **CI gates**: CI now runs 12 jobs + a `ci-success` aggregate required check — format, clippy, ts-check, lint, vitest, cargo test, migration test, **Playwright e2e**, cargo audit, npm audit, build, and gitleaks secret scan, with branch-protection guidance documented in the workflow header.
- **Evidence matrix (§13, ticket 45)**: `docs/evidence-matrix.md` maps every required screenshot to the Playwright test that asserts it and marks every row this environment cannot reach as *Not verified in this environment* with the exact blocker (live Navidrome, a GNOME/KDE session, an Android device, signing credentials). Screenshots land in a durable, gitignored `evidence/screenshots/` (plus `test-results/` for the HTML report) and are uploaded by CI as the `evidence-screenshots` artifact. New evidence rows: player collapsed, sync progress in flight (`syncNeverCompletes` shim mode), landing at the 768/1024 breakpoints.

### Changed

- **Coverage ratchet**: `npm run test:coverage` now enforces thresholds (85% statements, 78% branches, 82% functions, 87% lines — floors ~1–2 pts under the 2026-10-14 baseline of 85.92/80.34/83.91/88.84), so coverage cannot silently regress.
- **Vitest runs with `isolate: false`** (shared worker environment): full unit suite ~7m30s → **2m44s**, coverage run ~2m30s. The cross-file leakage that forced a revert in the previous slice is now fixed centrally in `vitest-setup.js`: `afterEach(vi.resetModules)` rebinds each file's SUT to its own `vi.mock` factories (the shared module cache used to freeze file A's mock bindings into modules later files asserted against), and the shared `document.activeElement` is un-shadowed after tests that replace the prototype getter with an own data property (otherwise `focus()` updates state reads never see). Verified with the deterministic harness `vitest run --no-file-parallelism` (1486/1486 with every file pair forced into one worker), the default parallel run (1486/1486), and the coverage run (thresholds pass).

- **Privacy defaults (P0)**: scrobbling is now **off by default** — a fresh install never sends now-playing pings or scrobbles until *Scrobble plays* is enabled — and **Require HTTPS is on by default**, so a public host over plain `http://` is refused at login. Loopback/LAN hosts are unaffected by Require HTTPS: they take a one-time cleartext warning whose acknowledgement is stored per server in the keychain (so it survives restarts, is scoped to that server, and can be withdrawn in Settings → Security). Turning Require HTTPS off never silently downgrades a public HTTP login — the typed-hostname confirmation is required on every attempt.
- Playlist conflict detection now probes the playlist **on the server** (`getPlaylist`); the previous in-memory queue compared the snapshot against the local DB, which cannot see other clients' changes.
- Server switch / Sign Out / Delete All Data discard the durable offline outbox for the affected server (rows would otherwise replay against the wrong or a dead server).
- Player init (and therefore queue restore) waits for auth initialization so the restored queue is read for the correct active server — fixes a startup race where the previous server's queue (or none) could load.
- Playback re-resolves stream URLs at play time (`resolvePlayUrl`) and at crossfade start; skips `file://` and falls back on empty/throw — queue state stays credential-free.
- Search page uses a generation counter so stale FTS responses cannot overwrite fresh results.
- Search multi-term FTS queries use **AND** (all terms must match) with prefix; previously OR returned too-broad results.
- Search results show provenance (**From local library** / **From server**); offline remote fallback shows a clear banner.
- Search Retry button re-runs the query (was a no-op assignment).
- Login shows a clear error when storage save fails (credentials may not persist).
- Home labels adjusted to match actual data sources (no "for you" claim over random picks).
- Home tab **Listen Now** → **Home**; shelf **Your Artists** → **Artists**.
- **Recently Added** cards show library date (`created`).
- Random home shelf hides when discover picks fail (no longer relabels first-page albums as random).
- `getAlbumList2` responses are status-checked (`check_status`) — failed album pages no longer look like empty library.
- Server-controlled entity IDs are percent-encoded in Subsonic query strings (download, getAlbum, getPlaylist, star/unstar).
- Frontend error text is scrubbed of Subsonic auth params (`u`/`t`/`s`) before toast/console (`redactAuthInText` / `sanitizeErrorMessage`).
- Android release network security config sets `cleartextTrafficPermitted="false"`; debug builds keep cleartext for LAN testing. `android:allowBackup="false"`.
- `RELEASE.md` documents SHA-256 checksum publishing for release artifacts.
- **Playback architecture**: the Rust `audio_engine.rs`/`rodio` path is **removed** — playback (play/pause/seek/volume/rate) is driven from TypeScript through `AudioController`; Rust only supplies the credential-free `stream://` protocol.
- **Global error hooks**: `window.onerror`/`unhandledrejection` handlers, a Rust panic hook, and a SvelteKit `+error.svelte` route — failures are logged through the sanitized funnel and surfaced once instead of silently or raw.
- **CTA/token contrast**: primary call-to-action colors retuned to meet WCAG AA (guarded by contrast tests).
- **Search pagination**: per-section **Load more** paging on local + remote search with a generation counter, merged results, and track year display (`COALESCE` track→album year).
- **Capability detection semantics**: a *failed* OpenSubsonic probe is optimistic (features shown — probe errors aren't proof of absence); a *completed* probe without the extension gates the feature off (lyrics button hidden, ReplayGain setting locked with an explanation).
- **Downloads UI**: Settings → Storage exposes the size cap (GB) and retention TTL (1–3650 days, default 30) with manual sweep and Full Resync; the downloads route shows resume/partial state.
- Docs reconciled with shipped behavior (README, SECURITY, PRIVACY, DESIGN, CONTEXT, CHANGELOG, PRD/TRD/RC_AUDIT accuracy notes) — see ticket 41.
- **Crossfade defaults to 2s** on installs that never wrote the preference (previously 0, i.e. a hard cut — there is no gapless engine, so "off" was a click, not silence). An explicitly stored `Off` (0) is still honoured; the default only applies when the setting was never configured or holds junk. Settings copy now states the default.
- **Landing page rebuilt** to the design-contract narrative (ticket 43): Hero → Listening ritual → Promises → Surfaces → Trust & privacy → Connection → CTA. The decorative waveform is replaced by the crate + record motif (sleeve, peeking grooved disc, mono catalog strip, amber now-playing state — static; it only spins on `/now-playing`). Protocol terms moved out of the first viewport into the Trust section where they are explained, the "not transcodes" over-claim became "Originals by default … cap the bitrate and only that changes", and the hardcoded hero track number became real positions with the now-playing indicator on the current row. New unit tests (10) guard section order, claim copy, and the no-jargon hero; Playwright asserts every section renders at 390 and 1280.
- **Design-language recon for the overhaul (slice 11, clean-room)**: `replica/recon.md` + `replica/features.csv` distill public-source reference research on **MD Vinyl** and **Apple Music Web** into a reusable execution brief — 5 reference screens analyzed against 7 Resonance surfaces, 12 borrowable patterns, and a 19-row must/should/could/skip feature matrix (7/5/4/3). Everything is translated through the DESIGN.md canon: amber stays the single accent, layering reads as surface-ladder + shadow (glassmorphism stays banned). The 7 reference captures are gitignored (`replica/screens/`); patterns only — no assets, copy, or code ship.
- **Landing page motion (slice 13)**: the hero stages its copy on the house 40ms stagger rhythm (`animate-fade-in stagger-1…5`; the player mock lands last on `stagger-6`), and the six below-fold sections reveal once as they enter the viewport (`.scroll-reveal` — slow-end 260ms `--ease-out` from the motion scale). Reveals are progressive: the pre-hidden state is armed only when IntersectionObserver exists, so without JS (or an observer) every section stays fully visible, and the global `prefers-reduced-motion` rule collapses the transition to an instant step (browser-verified at 390×844: all six sections reach opacity 1; under reduced motion at 0.01ms duration). CSS only by decision — `motion-svelte` was evaluated first and rejected as an abandoned experimental wrapper (v0.0.1, last published 2024-11) for what the existing entrance utilities already cover. +3 tests (hero stagger contract, no-observer visibility, per-instance observer reveal); frontend **1502/1502**.
- **Playback no longer blames the format for a server outage** (slice 14): WebKitGTK reports a stream fetch that never produced bytes — server down, connection refused, timeout — as `MEDIA_ERR_SRC_NOT_SUPPORTED` (code 4), the same code as a genuine decode failure. So when Navidrome was restarting, clicking play surfaced "This format isn't supported — skipping <track>" and dropped the track from the queue, when the real cause was the server being unreachable. `HtmlAudioController` now probes the stream URL on code 4 (no-cors HEAD, 3s timeout): no answer at all classifies as `unreachable` — "Server unreachable — will retry when online", one automatic retry, queue held intact; any HTTP answer keeps the honest `unsupported` reading. Classifier doc corrected (code 4 was never deterministic on WebKitGTK). +4 tests; frontend **1506/1506**.

### Fixed

- Identity/docs cleanup: LICENSE, CONTRIBUTING, Android `strings.xml`, `.env.example`, `package.json` name consistency.
- SECURITY.md, PRIVACY.md, PRD, PHASE_1_SPEC, and `memory/architecture.md` now match the codebase (Require HTTPS, command count, test counts, no phantom `error.ts`).
- SECURITY.md / PRIVACY.md rewritten from verified source (Android cleartext, backup flag, ID encoding, error redaction, wipe scope).
- Delta sync no longer clobbers local album `starred` flags from `getIndexes` payloads that omit starred.
- Playlist add/remove now write local `playlist_tracks` immediately (detail view stays accurate without full sync).
- **Queue no longer collapses to one track** on next/prev/auto-advance (advance paths no longer rebuild the queue via `playQueuedTrack`).
- **Restored queue survives shuffle toggles**: restore now seeds the original-order snapshot (`QueueManager.restore`); previously shuffle-off after restart emptied the queue.
- **Removing the playing track** now starts the track under the cursor (or stops playback when the queue empties); previously audio kept playing the removed track.
- **Server switch / Sign Out / Delete All Data** clear the playback queue (track IDs belong to the previous server).
- Scrobbles queued while offline are flushed on tab hide, app close, and startup (`flushScrobbles` was never called).
- **Playback failures classified per cause** (ticket 19): network vs. decode vs. auth vs. unsupported stream each get their own recovery path (retry, skip, re-mint) and a single metrics funnel (`recordPlaybackError`); no more blanket "Playback error".
- **Raw-error audit**: grep-backed test proving backend strings (`syncProgress.error`, `syncError`, `e.message` from Rust) never render verbatim in toasts or the sync bar.
- **onerror/unhandledrejection coverage**: unhandled promise rejections and script errors are captured, redacted, and counted instead of vanishing in the console.
- **Search input focuses on open**: the search page restores focus after the `autofocus` attribute is stripped on hydrate (regression test added; the previous test asserted the broken behavior as expected-fail).
- **Downloads never show a raw track ID**: missing/blank titles render as *Untitled track* in the active-row list and in exported filenames.
- **Custom ESLint rules are now tested**: `design/no-raw-hex`, `design/no-transition-all`, and `redact/no-raw-error-text` run through ESLint's own `Linter` with positive and exemption cases, so a rule that matches nothing can no longer look green.
- **Search field keeps the caret on arrival**: focus is now requested one macrotask after mount, because SvelteKit finishes every navigation by refocusing `<body>` (`reset_focus`), which ran *after* the page's mount effect and always undid it — the e2e assertion for "search input is focused on page load" was red at baseline for that reason.
- **E2E phone playback is modelled, not stubbed silent**: the shim registers the native-audio plugin's state Channel and pushes `{index, message}` frames for `set_source`/`play`/`pause`/`seek_to` (flushing at registration, because the player does not await `setSrc`), so phone-width vinyl/player screenshots show a playing player instead of a permanently paused one. The focus-visible evidence test also anchors on the greeting rather than a nav link the home orientation card makes ambiguous.
- **Prettier baseline repaired**: `src/routes/settings/__tests__/page.test.ts` was committed unformatted, so `npm run format:check` was red before this slice; reformatted (5 lines).
- **Second track change on the phone layout no longer fails** (ticket 46): `addStateListener`'s runtime returns a `PluginListener` object (`.unregister()`), not the `() => void` its own `.d.ts` declares, so the previous `this._unlisten?.()` call threw `TypeError` on every re-source and surfaced as *Could not load audio source*. The handle is normalized at the assignment (function or `.unregister()`), `NativeAudioController.dispose()` releases the listener when the player swaps backends at 768px (no handler accumulation), and the unit mocks now return the runtime shape so the suite can't pass on the declared fiction.
- **Non-Linux builds compile again**: `mpris.rs` gated `use serde::Serialize` to `target_os = "linux"` while `RepeatMode` derives `Serialize` unconditionally (its round-trip test runs on every OS), so every non-Linux target failed with *cannot find derive macro `Serialize`* — first surfaced by the Android build; the iOS CI job never caught it because it is `continue-on-error: true`. The import is no longer target-gated. Verified: `cargo check` on desktop, debug APK cross-compiled, installed, and launched on a physical Samsung SM-M526B (API 33).
- **Every build loaded a dev server instead of bundled assets**: `src-tauri/Cargo.toml` lacked the standard template's `[features] custom-protocol = ["tauri/custom-protocol"]`, so `cfg(dev)` stayed `true` in *all* build profiles — `tauri build` produced binaries (desktop releases in `release.yml` included) that expect a running dev server, and Android webviews failed with `ERR_CONNECTION_REFUSED` against `http://tauri.localhost/`. Feature added; the cargo build output now shows `cargo:dev=false` with `custom-protocol` in `checked_features`. Verified on device: the installed APK served the real bundled UI.
- **Login form trims keyboard whitespace from URL and username** (found on first physical-device login): mobile autocomplete silently appends a trailing space, so `darkshadow ` never matched the server user and Navidrome answered Subsonic error 40 *Wrong username or password* (visible in `podman logs navidrome` as `username="darkshadow "`). `handleLogin` now trims URL and username before validation, ack lookup, and submit — the bound fields visibly self-correct — while the password is deliberately never trimmed. Regression test added.
- **Deleted music no longer lives forever in the local library** (sync deletion reconciliation): the engine only ever upserted (`ON CONFLICT … DO UPDATE` — no production `DELETE`), so albums/tracks/playlists removed on the server stayed on disk indefinitely. Full sync now set-diffs the *complete* artist/album sets it already fetches and deletes rows the server no longer reports (FK cascade cleans tracks; an empty complete fetch is refused with a warning so a glitched server can't wipe local play stats); any album whose track count moved either way (`<>`, was `<`) is refetched and its track list set-diffed (failed fetches keep cache, unchanged); and the playlist set — complete on every run, delta included — is diffed too, so everyday *Sync* learns playlist deletions. Deltas can't learn deletions safely (`getIndexes?ifModifiedSince=` returns changed entries only), so `run_delta_sync` now delegates to the full pipeline when the last full sync is older than 7 days or was never recorded (marker `last_full_sync_ts`) — the same delegation shape as the existing no-baseline guard. Tests: 9 new engine tests; suite 484/484.

- **Track lists stop collapsing on phones** (the "overlapping at some places" report): at 390px the playlist row's title column resolved to ~34px ("Bre…") beside its reorder buttons and album/artist/search rows to ~29px — fixed by a **shared mobile row grid**: `app.css` media-scopes a 3-column template (index / art+title / actions) onto the *base* `.track-row-grid`, so the album header and its rows switch together and the desktop contract literal stays pinned; the Duration column drops into the row's subtitle (`· 5:12`) and the header's Time + spacer cells hide with it (no phantom grid row). The playlist's three-button reorder cluster hides below `md` and folds **Move up / Move down / Remove** into the row's own ⋯ overflow menu (`TrackRow` gains a `menuActions` snippet prop; menu chrome promoted to the shared components layer) — and below `md` the ⋯ is now the one persistent action cluster on *every* pointer type, which also lifts the old fine-pointer dead end (narrow desktop windows previously had neither the cluster nor the ⋯). Measured with Playwright at 390×844: header and rows both `24px 178px 76px`, titles render in full, cluster `display:none`, ⋯ reachable — evidence `evidence/screenshots/{playlist,album}-phone-rowgrid-fixed.png`; contracts pinned in `TrackRow.test.ts` + the playlist page suite (12 new tests; frontend 1498/1498).
- **Search has a clear control again**: the native `::-webkit-search-cancel-button` is suppressed in `app.css` with nothing in its place (touch users had to select-all and delete). A `Clear query` button now swaps into the palette chip's slot while a query is typed, empties the field and refocuses it — named distinctly from the no-results empty state's "Clear search" CTA so the two never share an accessible name.
- **Design audit docs reconciled with reality** (`DESIGN.md` §5 + `design-brief.md` §11): the four "Measured, not fixed" items are all closed — two by this slice (row collapse, search clear) and two were already stale when re-audited (the FullPlayer sheet *does* have a dismiss: chevron-down button + header swipe + Escape; hover-gated controls are `display`-gated per pointer capability since P0-8). The brief keeps its original text for provenance with a dated resolution addendum.
- **Playlist card meta line stops orphan-wrapping at 390px**: the count span ("3 tracks") collapsed to its min-content and split across lines — "3" on one line, "tracks" on the next — because the card comment's `truncate` keeps `min-width: auto` at its *full* text width as a flex item and outbid it for space. Every fixed fragment (count, separators, duration) is now `shrink-0 whitespace-nowrap` and only the comment may give (`truncate min-w-0`). Measured one line at 390×844 with Playwright (count 62×18px at an 18px line-height; comment absorbs the truncation at 92px); class contract pinned in the playlists page suite (+1 test; frontend **1499/1499**).

### Known limitations (still open)

- `getArtistInfo2` bio is plain text (HTML stripped — no `{@html}` rendering by design).
- Crossfade is desktop-only (the secondary `<audio>` fade path doesn't run on the native mobile player); gapless playback is not implemented.
- The mini-player (Now Playing bar) has no favorite/heart control — starring lives on the full player and the track-row menu; queue reordering is Move up/down buttons, not drag-and-drop.
- MPRIS is unit-tested but has not been verified in a live GNOME/KDE desktop session (manual procedure documented in ticket 21). Android has been exercised manually on a physical Samsung SM-M526B (API 33) — install, launch, bundled UI, live-server round-trip — but no automated on-device test exists; iOS builds have not been verified on physical devices. On Android the secure-storage plugin fails to initialize its keychain store (`Failed to load credentials … The system keychain could not be written` in logcat), so logins there are session-only until the plugin's Android backend is fixed.

## [0.1.0-beta.1] — 2026-09-11

First public beta release of Resonance.

### Added

- SvelteKit desktop music client built with Tauri and Rust.
- Offline playback and download management.
- SQLite and FTS5 library search.
- Subsonic authentication and server synchronization.
- Queue persistence and playback preferences.
- Playwright E2E specifications, currently not executed in CI.

### Changed

- Authentication probing now goes through Rust Tauri IPC.
- New Subsonic logins use 16-character salts.
- Metadata responses are limited before JSON deserialization.
- FTS5 search input is sanitized and bounded.
- CI dependency audits fail on high-severity vulnerabilities.
- Security documentation now reflects actual network and capability behavior.

### Fixed

- Production builds no longer fail on dynamic routes.
- Clippy warnings and duplicated lint attributes were removed.
- Dynamic star/unstar table selection now uses an explicit allowlist.
- Repository formatting is consistent with the project configuration.

### Security

- SEC-01: Added client-side login rate limiting: three failed attempts trigger a 30-second lockout.
- SEC-02: Moved authentication-related server probing from webview `fetch()` to Rust IPC.
- SEC-03: Sanitized and bounded FTS5 search input.
- SEC-04: Increased newly generated authentication salts from 6 to 16 characters.
- SEC-05: Fixed production build failures affecting dynamic routes.
- SEC-06: Resolved Clippy failures and removed misleading/dead assertions.
- SEC-07: Corrected security documentation so CSP, capabilities, networking, rate limiting, and audit behavior are accurately described.

### Known limitations

- Login rate limiting is authoritative Rust-side (in-memory on `ping_server`, 3 failures → 30s lockout, resets on app restart); it can be bypassed by a local attacker and does not replace server-side rate limiting.
- Media and cover-art requests may use webview networking by design; authentication-related probing uses Rust IPC.
- Playwright E2E specifications exist but are not yet executed in CI.
- The project is an early public beta and may contain undiscovered defects.
