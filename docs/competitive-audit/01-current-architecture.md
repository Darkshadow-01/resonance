# Deliverable 2 — Resonance: current architecture report

> Method: read-first inspection of this repository (source, ADRs, docs, tests) on
> 2026-11-28. Every claim is tagged **OBSERVED** (file:line), **INFERRED** (basis
> stated) or **UNKNOWN** (what would settle it). This report is the baseline the
> gap analysis (Deliverable 8) measures against.

## 1. System overview

Resonance is a **local-first Navidrome/Subsonic client** with a three-layer shape:

```
SvelteKit webview (Svelte 5 runes, Tailwind v4, strict TS)
        │  Tauri IPC (invoke) + events
Tauri 2 shell (src-tauri/src/) — ~126 commands, stream:// protocol, MPRIS
        │
resonance-core (src-tauri/core/) — tauri-free domain: Subsonic client,
        SQLite store + FTS5, sync engine, queue, downloads, outbox, audio engine
        │
Subsonic server (Navidrome)  +  OS keychain  +  local filesystem (covers, downloads)
```

- **OBSERVED:** ADR-0011 (`docs/adr/0011-tauri-free-domain-core.md`) splits the
  domain core from Tauri so the core can be reused by future shells; the
  workspace in `src-tauri/Cargo.toml` has members `core`, `keychain`,
  `desktop`, `media-session`, `android-context`.
- **OBSERVED:** the frontend is a static SPA (`svelte.config.js`:
  `adapter-static`, `ssr = false`) — no server component anywhere.
- **INFERRED:** the layering exists so tests can run headless: 680+ Rust tests
  run against in-memory SQLite and fake Subsonic APIs (`core/src/test_helpers.rs`),
  and the e2e harness replaces all IPC (`tests/e2e/fixtures/shim.ts`).

## 2. Frontend architecture

| Concern           | Implementation                                                                                                                                                                                                                    | Evidence                                                        |
| ----------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------- |
| Framework         | Svelte 5 runes (`$state`, `$derived`), SvelteKit routes, TypeScript strict + `noUncheckedIndexedAccess`                                                                                                                           | OBSERVED `package.json`, `tsconfig.json`                        |
| Routing           | File-based: `home`, `album`, `artist`, `track`, `playlist(s)`, `search`, `queue`, `now-playing`, `downloads`, `genres`, `folders`, `login`, `settings`, `diagnostics`, `+error`                                                   | OBSERVED `src/routes/`                                          |
| State             | Class-based stores: `player.svelte.ts` (1,813 lines — the playback orchestrator), `queue_client.ts` (QueueManager wrapper), `auth`, `capabilities`, `downloads`, `sync-progress`, `commandPalette`, `toast`                       | OBSERVED `src/lib/stores/`                                      |
| Services          | Plain TS modules over `invoke`: `subsonic`, `sync`, `star`, `rating`, `playlists`, `scrobble`, `lyrics`, `download`, `discovery`, `play_stats`, `offline-outbox`, `coverart`, `prefs`, `metrics`, `mpris`, `keyboardShortcuts`, … | OBSERVED `src/lib/services/`                                    |
| Audio abstraction | `audio_controller.ts` — interface with three implementations: `RustAudioController` (desktop default), `HtmlAudioController` (device-failure fallback), `NativeAudioController` (mobile plugin)                                   | OBSERVED CONTEXT.md §AudioController, `audio_controller.ts:160` |
| Prefs             | localStorage, namespaced (`resonance.*`): vinyl mode, crossfade seconds, replaygain mode, max bitrate, reduce-transparency, accent, sort prefs                                                                                    | OBSERVED `src/lib/services/prefs.ts`                            |
| Search UI         | Debounced 150 ms → Rust FTS5 query; recent searches persisted                                                                                                                                                                     | OBSERVED `docs/PRD.md:83`, `recent-searches.ts`                 |
| Error handling    | `sanitizeErrorMessage`/redact (37 call sites — the largest frontend hub per graft), typed keychain errors with static user-safe copy, hidden `/diagnostics` log                                                                   | OBSERVED `src/lib/utils/redact.ts`, `auth.ts:103`, README:24    |
| i18n              | **None.** No locale/translation framework in `src/`                                                                                                                                                                               | OBSERVED (grep for i18n/locales/`$t(` returns nothing)          |

**Notable:** `player.svelte.ts` is a 1,800-line orchestrator — INFERRED: the
main maintainability concentration on the frontend; queue logic itself is kept
separate and pure (`QueueManager`, CONTEXT.md §QueueManager).

## 3. Data layer

- **SQLite** (bundled rusqlite, single `Mutex<Connection>`, WAL), tables:
  `artists`, `albums`, `tracks`, `playlists`, `playlist_tracks`,
  `track_downloads`, `sync_state`, `queue_state`, `scrobble_queue`,
  `offline_mutations`, `rate_limit_state` + FTS5 shadow tables
  (`artists_fts`, `albums_fts`, `tracks_fts`). OBSERVED `core/src/db.rs:44-238`.
- **Server isolation:** every table is `server_id`-scoped (ADR-0003); FTS
  rebuild migration at `db.rs:356`.
- **Schema migrations** are hand-written `*_new` table rebuilds in `db.rs`
  (OBSERVED: `db.rs:407-579`) — no migration framework.
- **Queue persistence:** `queue_state` (debounced, per server) so playback
  survives restart; never sent to the server. OBSERVED CONTEXT.md §Queue.

## 4. API architecture (Subsonic client)

- Rust `SubsonicClient` (`core/src/subsonic_client.rs`, the repo's biggest file)
  builds authenticated URLs, serde response structs, executes requests; narrow
  traits (`SyncApiClient`, `StarApiClient`, `RatingApiClient`,
  `ScrobbleApiClient`…) let command handlers test against fakes.
  OBSERVED CONTEXT.md §SubsonicClient.
- **Protocol:** `v=1.16.1` declared, token auth `MD5(password+salt)`, client id
  `c=resonance`. OBSERVED `subsonic_client.rs:43`, `PRD.md:15`.
- **Streaming negotiation (three-way):** `format=raw` (original quality,
  default) · `maxBitRate=N&format=mp3` (user cap) · `format=mp3&maxBitRate=…`
  (transcode _fallback_ when the engine can't decode the stored file).
  OBSERVED `subsonic_client.rs:76-124`. Named `mp3` deliberately so a server
  configured to emit Opus never delivers a codec the engine can't decode.
- **Capability detection:** OpenSubsonic `getOpenSubsonicExtensions` probed per
  server; lyrics gate on `songLyrics`, ReplayGain on `replayGain`; completed
  empty probe gates off, failed probe stays optimistic. OBSERVED
  `capabilities.svelte.ts:1-34`.
- **Rate limiting:** a persisted local brute-force lockout
  (3 failures → exponential backoff 30 s…15 min), documented in-code as _not_ a
  security boundary. OBSERVED `commands/rate_limit.rs:1-24`.
- **Sync:** delta sync is the default (`getScanStatus` + `getIndexes`, fallback
  to full when no baseline); playlists refreshed outside getIndexes.
  OBSERVED `core/src/sync_engine.rs:475-797`.
- **Playlist rules:** deliberately _never_ evaluated client-side — smart
  playlists are server-owned and badged. OBSERVED `subsonic_client.rs:1676`.

## 5. Playback pipeline

Two paths share one credential-free URL scheme:

1. **Desktop default — native Rust engine** (`core/src/audio/`, ADR-0005):
   `HTTP range fetch → 64 KB block cache (MRU 8) → symphonia decode → channel
mapping → rubato resample → ring (750 ms) → cpal output`. Two threads
   (decode + device callback) meet at a mutex-guarded ring. OBSERVED
   CHANGELOG 19f-c1 entry, `audio/{engine,decode,source,mix,resample,output,dsp}.rs`.
2. **Fallbacks:** HTML `<audio>` (device-open failure; not gapless), mobile
   native-audio plugin. OBSERVED CONTEXT.md §AudioController.

**DSP already in the engine (all unit-tested, measured):**

| Capability                                                    | State                                                                                                      | Evidence                                                                                                                                     |
| ------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| Gapless                                                       | Shipped (MP3/FLAC/WAV sample-exact; AAC-in-MP4 priming caveat, since patched — commit d2419bd)             | OBSERVED `decode.rs` tests, git log                                                                                                          |
| 10-band EQ                                                    | **Engine + IPC + controller method exist; no UI anywhere**                                                 | OBSERVED `audio_engine_set_eq_bands` (`audio_engine.rs:559`), `audio_controller.ts:767`; grep of `src/**/*.svelte` for `setEqBands` = 0 hits |
| ReplayGain                                                    | Shipped, capability-gated, track/album modes + clip prevention                                             | OBSERVED `dsp.rs:318-493`, `prefs.ts:315`                                                                                                    |
| Crossfade                                                     | Shipped (equal-power, 1–12 s; gapless rule table: never between album tracks / skips / streams)            | OBSERVED `dsp.rs:39-43, 511+`                                                                                                                |
| Bitrate cap                                                   | Shipped (pref `max_bitrate`)                                                                               | OBSERVED `prefs.ts:206`                                                                                                                      |
| Vinyl mode / ambient                                          | Shipped (full player, motion pref)                                                                         | OBSERVED `prefs.ts:88-197`                                                                                                                   |
| Sample-rate handling                                          | Shipped (rubato sinc; passthrough when rates match)                                                        | OBSERVED `resample.rs`                                                                                                                       |
| Channel mapping                                               | Shipped for 1↔2 (unity mono→stereo, average stereo→mono); anything else **refused** (surround = ticket 53) | OBSERVED `mix.rs`                                                                                                                            |
| Playback speed                                                | Only on HTML/mobile controllers — **not** the desktop engine                                               | OBSERVED README:19                                                                                                                           |
| EQ/AutoEQ UI, visualizers, waveform seek, per-output profiles | **Absent**                                                                                                 | OBSERVED (no code)                                                                                                                           |

**Stream URL security:** webview sees only `stream://localhost/<id>`; Rust
resolves credentials at play time; `u`/`t`/`s` never appear in media URLs, DOM
or persisted queue. OBSERVED CONTEXT.md §Stream URL.

## 6. Offline, sync, and resilience

- **Downloads:** Rust `download_manager.rs` — concurrent, atomic writes, crash
  recovery, resume, TTL, LRU cap (default 5 GB), configurable folder (recent
  commit 841ef0c). Offline playback switches to local `file://`.
  OBSERVED README:12, `download_manager.rs`.
- **Mutation outbox:** `offline_mutations` table — star toggles, ratings,
  playlist edits queue in SQLite, replay with backoff; playlist conflicts
  probed and discarded, never clobbered. OBSERVED README:15,
  ADR-0004.
- **Scrobble queue:** `scrobble_queue` table with retry; opt-in, off by
  default; submits to the _server's_ `scrobble` endpoint (server handles
  Last.fm/ListenBrainz). OBSERVED `scrobble.ts:25-39`, PRD:85.
- **Play stats:** local `play_count`/`last_played_at` with presence-based
  reconciliation against `getTopSongs`/`getNowPlaying` (server exposes no play
  counts). OBSERVED `play_stats.ts:10-30`.
- **Known unverified:** real network drop mid-download, live-server error
  handling — no harness can produce them; documented in
  `docs/evidence-matrix.md:74-75`.

## 7. Caching

- Cover art: LRU index over a covers dir with size cap and hydration
  (`core/src/cover_cache.rs` — `safe_cover_path`, `evict_to_cap`, `hydrate_dir`).
  OBSERVED.
- Audio: 512 KB MRU block cache in the engine source layer. OBSERVED CHANGELOG 19c.
- Metadata: the SQLite library _is_ the cache ("Speed over Spinners" PRD §9).
- No HTTP-level cache beyond that; every cover miss is a server request
  (INFERRED from `cover_fetch_url`).

## 8. Security & privacy posture

- Zero telemetry by design (PRD §10); only the user's server plus an optional
  third-party artist image fetched through an SSRF-hardened `cover://remote`
  proxy. OBSERVED PRD:100-103.
- Credentials: OS keychain (Tauri secure-storage plugin today; a native
  `keyring` crate implementation in `src-tauri/keychain` shares the same entry).
  OBSERVED `auth.ts:2`, `keychain/src/lib.rs`.
- Cleartext HTTP refused for public servers; per-server LAN acknowledgement.
  OBSERVED README:21, ADR-0002.
- Rust lints deny `unwrap/expect/panic` (warn), release profile strip+LTO.
  OBSERVED implementation-plan Phase 3.5.
- Docs claims are guarded by tests (`docs-claims.test.ts` FORBIDDEN/REQUIRED
  lists). OBSERVED evidence-matrix sign-off.

## 9. Design system

- `DESIGN.md` v3 (678 lines): warm-charcoal McIntosh/Marantz-inspired palette
  (canvas `#141210`, tube amber `#E8A43A`), 5-step surface ladder, AA-audited
  text tiers with **measured** contrast ratios, bounded glassmorphism
  (ADR-0008: overlay-only allow-list, measured paint cost +46% p50 at 20 px),
  vinyl motion vocabulary, and **enforcement tests** (`design-enforcement.test.ts`
  ratchets: single-file `backdrop-filter`, contrast pins, geometry pins).
  OBSERVED DESIGN.md §1-§9.
- Status honesty in the canon itself: **Shipped** vs **Specified** per item;
  §9 specs (accent system, configurable surfaces, Android widget) are marked
  _not built_. OBSERVED DESIGN.md:5-22, 555.

## 10. Testing & CI

- **Vitest** (~1,726 tests / 115 files as of 2026-10-24 — exact count being
  re-measured for this audit), **Rust** (680 tests), **Playwright e2e** (19
  specs incl. axe a11y, glass surfaces at two viewports, keyboard shortcuts),
  `docs-claims` honesty ratchets, an eval harness (`npm run eval`) for library
  metrics. OBSERVED `package.json`, `tests/e2e/`, `docs/eval.md`.
- **CI:** three GitHub workflows (CI, mobile, release integrity) exist but have
  **never run — no remote configured**. OBSERVED implementation-plan:120.
- Evidence discipline: `docs/evidence-matrix.md` separates verified (21 rows,
  assertion-anchored) from not-verified (7 rows with named blockers), signed by
  a reality-checker pass. OBSERVED.

## 11. Strengths (preserve these)

1. **Evidence-first culture** — claims are test-anchored; unverifiable things
   are documented as unverified. Rare in this space; competitors' marketing
   pages rarely are.
2. **Native audio engine** with measured DSP (EQ response, resampler frame
   counts, bit-identical passthrough) — architecturally comparable to Sonora/Nori
   territory.
3. **Offline-first correctness**: server_id isolation, durable outbox, atomic
   downloads, conflict probing.
4. **Credential-free stream protocol** — a security property most competitors
   lack (they embed `u/t/s` in media URLs).
5. **Tauri-free domain core** (ADR-0011) — cheaper to port than a webview-tangled
   codebase.
6. **Design canon with mechanical enforcement** — unique in the compared field
   (per `docs/competitive/README.md` A13).

## 12. Weaknesses / tech debt (candidates for the roadmap)

| #   | Finding                                                                                                  | Evidence                   | Class                                             |
| --- | -------------------------------------------------------------------------------------------------------- | -------------------------- | ------------------------------------------------- |
| W1  | **EQ is dead code for users** — engine, IPC command and controller method ship; no UI calls `setEqBands` | grep = 0 UI hits           | Missing UX (cheap to surface)                     |
| W2  | **No i18n** — English only; competitors ship 18 (Sonora) / community Weblate (Naviamp)                   | no i18n framework          | Missing                                           |
| W3  | **Lyrics are server-only** — no LRCLIB/external fallback (Nori/Naviamp/Supersonic have one)              | `commands/lyrics.rs:46-47` | Missing                                           |
| W4  | **No client-side smart-playlist rules** (deliberate; Naviamp/Nori offer editors)                         | `subsonic_client.rs:1676`  | Deliberate trade-off — revisit only with evidence |
| W5  | **No EQ/AutoEQ presets, per-output profiles, waveform, visualizers**                                     | absent                     | Missing                                           |
| W6  | **No casting, radio, remote-control/jam features, Android Auto/CarPlay/widgets**                         | absent                     | Missing (platform-heavy)                          |
| W7  | **`player.svelte.ts` 1,813 lines** — concentration risk                                                  | wc -l                      | Maintainability                                   |
| W8  | **Hand-rolled SQLite migrations** — no framework; every schema change is a rebuild script                | `db.rs:407+`               | Debt (works; risk grows)                          |
| W9  | **CI never ran** — workflows untested against a real remote                                              | implementation-plan:120    | Process                                           |
| W10 | **Android is a dev target** — logins don't survive restart, no background playback (ADR-0009)            | README:76                  | Known gap                                         |
| W11 | **Playback speed missing on desktop engine**                                                             | README:19                  | Parity gap                                        |
| W12 | **No light theme** (PRD non-goal; competitors ship light themes)                                         | PRD:54                     | Product choice                                    |

_Test-suite counts and CI status will be updated with measured numbers from
this audit's baseline run._
