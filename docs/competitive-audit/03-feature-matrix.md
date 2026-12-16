# Deliverable 03 — Feature matrix (A1–A14)

> Axis scheme inherited from `docs/competitive/README.md` §2. Products:
> **Sonora** (02a), **Naviamp** (02b), **Nocturne** (02c), **Nori** (02d),
> **Resonance** (01). Evidence tags: **OBSERVED** (file:line / URL), **INFERRED**,
> **UNKNOWN** — teardown section refs (e.g. `02a §3`) point to the detailed
> evidence. No app was run by us; states reflect code/docs inspection only.

## Legend

| Glyph | State                                               |
| ----- | --------------------------------------------------- |
| ✅    | Fully implemented (evidence read)                   |
| 🟡    | Partially implemented / mechanism present with gaps |
| ❌    | Not implemented (evidence of absence read)          |
| ❓    | Unknown / not verifiable in this audit              |
| ➖    | N/A for this product on this axis                   |

Confidence note: cells without a file:line carry the confidence of the teardown
section they cite. "Absence" claims (❌) are grep-backed within the cloned
snapshot unless noted.

---

## A1 — Platforms shipped

| Feature              | Sonora                          | Naviamp                                       | Nocturne                | Nori                                   | Resonance                                                         |
| -------------------- | ------------------------------- | --------------------------------------------- | ----------------------- | -------------------------------------- | ----------------------------------------------------------------- |
| Desktop OSes         | ✅ macOS/Linux/Windows (02a §1) | ✅ Win/macOS/Linux (02b §1)                   | ❌ Linux only (Flatpak) | ✅ Win/macOS/Linux + terminal (02d §1) | 🟡 Linux + Win/macOS matrix & bundles (`release.yml`; CI pending) |
| Mobile               | ➖                              | ✅ Android + iOS + Android TV + tvOS (02b §1) | ➖                      | ✅ Android/TV + iPod touch (02d §1)    | 🟡 Android                                                        |
| Web client           | ➖                              | ➖                                            | ➖                      | 🟡 in development (02d §2)             | ❌                                                                |
| One codebase breadth | 🟡 Rust, desktop-only           | ✅ Kotlin MP → 7 platform families            | ❌ GTK only             | ✅ Rust core → 6+ clients              | 🟡 Svelte+Rust → Desktop (Linux/Win/macOS) + mobile target        |

**Read:** Naviamp and Nori win A1 outright. Resonance's A1 story (Android +
Linux from one codebase) is real but narrow versus Nori's client fan-out —
which is exactly what ADR-0011 (core extraction) is positioned to unlock.

## A2 — Playback depth

| Feature                        | Sonora                                                                               | Naviamp                                    | Nocturne                                                    | Nori                                                           | Resonance                                                                                                 |
| ------------------------------ | ------------------------------------------------------------------------------------ | ------------------------------------------ | ----------------------------------------------------------- | -------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------- |
| Gapless                        | ✅ `sound/src/sink.rs:127` (02a §4)                                                  | ✅ BASS (02b §4)                           | 🟡 `about-to-finish` preload, not aurally verified (02c §5) | ✅ per-format joins, encoder delay told (`offload.rs`, 02d §4) | ✅ engine (01)                                                                                            |
| Crossfade                      | ❓ not evidenced                                                                     | ✅ BASS (02b §4)                           | ❌ grep-negative (02c §5)                                   | ✅ + AutoMix transitions (02d §4)                              | ✅ engine (01)                                                                                            |
| EQ                             | ✅ presets, per-output device rules, 50-step undo (`state/src/equalizer.rs`, 02a §4) | ✅ mixer settings (02b §4)                 | ✅ 6-band GSettings (02c §5)                                | ✅ AutoEQ + per-output profiles (02d §4)                       | ✅ 10-band EQ + preamp + clip guard + per-output device profiles (`AcousticComfortPopover`)               |
| ReplayGain / loudness          | ✅ Gain/Limited handling (02a §4)                                                    | ✅ (02b §4)                                | ✅ rgvolume+rglimiter, track/album (02c §5)                 | ✅ applied as volume, never re-encoded (02d §4)                | ✅ engine (01)                                                                                            |
| Bit-perfect / exclusive output | ❓                                                                                   | ❌ #609 asks for signal-path view (02b §4) | ❌                                                          | ❌ (DSP offload is the opposite bet)                           | ❌                                                                                                        |
| Codec breadth (incl. Opus)     | ✅ symphonia broad features (02a §4)                                                 | ✅ BASS+addons incl. Opus/WebM (02b §4)    | ✅ GStreamer runtime set (02c §5)                           | ✅ vendored symphonia + `vendor/opus-rs` (02d §2)              | 🟡 symphonia + `opus-decoder` (stereo native; `>2ch`/5.1 via BS.775 or server transcode; Rust CI pending) |
| Visualizer                     | ✅ `sound/src/spectrum/` (02a §4)                                                    | ✅ Metal/Skia shader translators (02b §4)  | ✅ spectrum element (02c §5)                                | ❓                                                             | ❌                                                                                                        |
| Playback error recovery        | ❓                                                                                   | ❓                                         | ❌ bus errors only logged, `player.py:344` (02c §5)         | ✅ DSP stall watchdog (02d §4)                                 | ✅ codec/layout transcode recovery + classified retry + buffer health telemetry & stability profiles      |

**Read:** Resonance now ships 10-band EQ, auto clip-guard, per-output-device EQ profiles, live buffer health telemetry, and selectable jitter buffer stability (`750 ms` / `1500 ms`) alongside stereo Opus and BS.775 5.1 downmix (pending Rust CI run). Visualizers remain absent, and Nocturne's missing error recovery remains the audit's clearest "don't do this" on A2.

## A3 — Library scale & speed

| Feature                        | Sonora                                                              | Naviamp                                                                      | Nocturne                                                     | Nori                                                   | Resonance                                                                                |
| ------------------------------ | ------------------------------------------------------------------- | ---------------------------------------------------------------------------- | ------------------------------------------------------------ | ------------------------------------------------------ | ---------------------------------------------------------------------------------------- |
| Persistent local library index | 🟡 rusqlite `storage`+`catalog`; full mirror scope UNKNOWN (02a §2) | ❓ SQLDelight targets playback/queue/downloads; full mirror UNKNOWN (02b §2) | ❌ no persistent library cache across restarts (#93, 02c §8) | ✅ SQLite FTS5 + `cache_policy.rs` (02d §2)            | ✅ SQLite FTS5/WAL (01)                                                                  |
| Full-text search               | 🟡 `search3`-backed (02a §3)                                        | 🟡 (02b §3)                                                                  | 🟡 server search3 (02c §4)                                   | ✅ instant local results (02d §5)                      | ✅ FTS5 + Cmd/Ctrl+K unified Spotlight (tracks/albums/artists/playlists/facets/commands) |
| Measured search/perf baselines | ❓                                                                  | 🟡 `docs/performance/` exists (02b §2)                                       | ❌                                                           | ✅ `docs/developers/perf.md` method + benches (02d §2) | ❓ (eval harness = roadmap)                                                              |

**Read:** Nori is the only competitor with a _written_ performance method;
Resonance has the storage to match it but no published numbers.

## A4 — Offline & sync

| Feature                                       | Sonora                                              | Naviamp                                    | Nocturne                       | Nori                                                             | Resonance                  |
| --------------------------------------------- | --------------------------------------------------- | ------------------------------------------ | ------------------------------ | ---------------------------------------------------------------- | -------------------------- |
| Downloads                                     | ✅ `state/src/downloads.rs` (02a §4)                | ✅ offline dashboard (02b §5)              | ✅ `/rest/download` (02c §4.5) | ✅ `transfers` crate (02d §3)                                    | ✅ (01)                    |
| Prefer-downloaded playback                    | ❓                                                  | 🟡 observed-vs-requested gap #500 (02b §7) | ❓                             | ✅ `resolve_now()` single seam (`core/src/stream.rs:11`, 02d §3) | ✅ (01)                    |
| Adaptive download scheduling                  | ✅ 2-concurrent, exponential rest, ease-in (02a §4) | ❓                                         | ❌                             | ✅ burst-while-awake prefetch (`ahead.rs`, 02d §4)               | 🟡 fixed concurrency (01)  |
| Durable mutation outbox (offline-safe writes) | ❓                                                  | 🟡 persisted scrobble queue (02b §3)       | ❌                             | 🟡 queue/transfer durability (02d §3)                            | ✅ **offline outbox** (01) |

**Read:** Resonance's outbox remains a genuine differentiator; Nori's
burst-prefetch is the download-side idea to beat.

## A5 — Lyrics

| Feature                    | Sonora                             | Naviamp                                  | Nocturne                                                  | Nori                                                    | Resonance                                    |
| -------------------------- | ---------------------------------- | ---------------------------------------- | --------------------------------------------------------- | ------------------------------------------------------- | -------------------------------------------- |
| Server/OpenSubsonic lyrics | ✅ `getLyricsBySongId` (02a §3)    | ✅ structured→legacy preference (02b §3) | ✅ `navidrome.py:434-453` (02c §4.3)                      | ✅ `getLyricsBySongId` (02d §3)                         | ✅ server lyrics (01)                        |
| Synced + karaoke rendering | ✅ karaoke lyrics (README, 02a §5) | ✅ (site, 02b §5)                        | ✅ per-word alpha lerp, `lyrics_page.py:16-68` (02c §3.3) | ✅ word-synced (02d §5)                                 | 🟡 server lyrics only; synced = Track B (01) |
| External provider fallback | ✅ `lyric-sources` crate (02a §2)  | 🟡 (02b §3)                              | ✅ LRCLIB cascade + write-back (02c §4.3)                 | ✅ 11 services raced (`lyrics/src/services.rs`, 02d §5) | ❌                                           |

**Read:** Lyrics is Resonance's weakest shipping axis — all four competitors
render synced/karaoke; we do not.

## A6 — Output targets / casting

| Feature                | Sonora                                | Naviamp                                             | Nocturne              | Nori                                                    | Resonance                                              |
| ---------------------- | ------------------------------------- | --------------------------------------------------- | --------------------- | ------------------------------------------------------- | ------------------------------------------------------ |
| Local output selection | ✅ `outputs.rs`/`devices.rs` (02a §4) | ✅ (02b §4)                                         | ❓                    | ✅ `nori-devices` (02d §4)                              | 🟡 default device only (01)                            |
| Chromecast/Cast        | ❌ #995 open (02a §6)                 | 🟡 picker + plans (`cast-playback-plan.md`, 02b §4) | ❌ #196 open (02c §7) | 🟡 `engine/src/cast/` + `no_std` sink protocol (02d §4) | ❌                                                     |
| DLNA/UPnP, Sonos       | ❌ #1238 open                         | ❌ #607 open                                        | ❌                    | ❓                                                      | ❌                                                     |
| Jukebox mode           | ❓                                    | ❓                                                  | ❓                    | ❓                                                      | ✅ Subsonic `jukeboxControl` + `OutputTarget` switcher |

**Read:** Nobody in this set has shipping DLNA/Sonos; Naviamp is closest to
Cast, while Resonance now ships Subsonic Jukebox Mode (`This Device` vs
`Server Jukebox`). A6 Chromecast/DLNA stay Track B with no lost ground.

## A7 — Customisation

| Feature                   | Sonora                                                | Naviamp                                           | Nocturne                                                     | Nori                                       | Resonance                       |
| ------------------------- | ----------------------------------------------------- | ------------------------------------------------- | ------------------------------------------------------------ | ------------------------------------------ | ------------------------------- |
| Themes / accent colour    | ✅ adaptive themes, icon packs, transparency (02a §5) | ✅ album-art colors + Aurora gradients (02b §5)   | ✅ ColorThief dynamic accent (`player.py:661-712`, 02c §3.2) | ✅ `nori-look` colors-from-covers (02d §5) | 🟡 accent system partial (01)   |
| Cover-art-derived theming | ❓                                                    | ✅ (02b §5)                                       | ✅ (02c §3.2)                                                | ✅ (02d §5)                                | ❌                              |
| Player layout adaptivity  | 🟡 workspace split + fullscreen shells (02a §5)       | ✅ **five player sizes** by window width (02b §5) | 🟡 bottom-sheet→fullscreen ladder (02c §3)                   | ✅ five clients, one design (02d §5)       | 🟡 mini-bar + full overlay (01) |
| Home row pin/hide         | ❓                                                    | 🟡 (02b §5)                                       | 🟡 user-hideable sidebar sections (02c §3)                   | ❓                                         | ❓ not evidenced                |

## A8 — Discovery

| Feature                  | Sonora                                                       | Naviamp                                                      | Nocturne                                              | Nori                                                  | Resonance                          |
| ------------------------ | ------------------------------------------------------------ | ------------------------------------------------------------ | ----------------------------------------------------- | ----------------------------------------------------- | ---------------------------------- |
| Mixes / radio / stations | ✅ station crate + `getSimilarSongs` radio (02a §3)          | ✅ Sonic Mix/Path, radio, charts (02b §5)                    | 🟡 autoplay = similar-songs (02c §8)                  | ✅ on-device taste-model mixes (02d §5)               | ❌ (Track B)                       |
| Listening stats / recap  | ❌ #1168 open (02a §6)                                       | ❓                                                           | ✅ monthly Playback recap (`base.py:626-638`, 02c §8) | ✅ stats screen (02d §5)                              | 🟡 raw `play_counts`, no view (01) |
| Smart playlists          | ✅ client-authored rules → server (`client.rs:1162`, 02a §3) | ✅ rules JSON → server (`NavidromeProvider.kt:2191`, 02b §3) | ❌                                                    | ✅ `smart` crate (02d §3)                             | ❓ not evidenced                   |
| Scrobbling               | ✅ 5 client-direct backends (02a §3)                         | ✅ playbackReport + persisted fallback (02b §3)              | ✅ server + ListenBrainz (02c §4.4)                   | ✅ Last.fm/ListenBrainz/Libre.fm per profile (02d §3) | ✅ via server (01)                 |

**Read:** Smart playlists and mixes are table stakes among the top three;
Resonance has neither shipping. Scrobbling _via server_ remains our simpler,
privacy-cleaner story — but Sonora/Nori's direct backends work on servers with
no scrobble config.

## A9 — Server compatibility

| Feature                           | Sonora                              | Naviamp                                    | Nocturne                             | Nori                                    | Resonance                                                |
| --------------------------------- | ----------------------------------- | ------------------------------------------ | ------------------------------------ | --------------------------------------- | -------------------------------------------------------- |
| Subsonic/OpenSubsonic             | ✅ (02a §3)                         | ✅ + maintained API audit (02b §3)         | ✅ ~40 endpoints (02c §4)            | ✅ (02d §3)                             | ✅ (01)                                                  |
| Multi-server                      | ✅ `identity()` per server (02a §3) | ✅ connections + account switcher (02b §5) | 🟡 one active integration (02c §4.2) | ✅ profiles (02d §3)                    | ✅ (01)                                                  |
| Multi-library (`getMusicFolders`) | ✅ (02a §3)                         | ❓                                         | ✅ (02c §4.1)                        | ✅ (02d §3)                             | ✅ (01)                                                  |
| Other backends (Jellyfin etc.)    | ✅ Jellyfin/Plex/Spotify/… (02a §2) | ✅ Jellyfin (+profiles) (02b §2)           | ✅ Jellyfin/Bandcamp/Local (02c §1)  | 🟡 YTM/SoundCloud as providers (02d §1) | ❌                                                       |
| API-key auth path                 | ❓                                  | ❓                                         | ✅ error 41/42 fallback (02c §4.2)   | ✅ configured-key path (02d §3)         | ❌                                                       |
| OpenSubsonic capability probe     | ❓                                  | ✅ audit-driven gating (02b §3)            | ❌ silent `{}` failures (02c §4.1)   | ❓                                      | ❓ (evidence-matrix covers protocol, probe not verified) |

## A10 — Privacy

| Feature                                | Sonora                                              | Naviamp                                | Nocturne                                                              | Nori                             | Resonance         |
| -------------------------------------- | --------------------------------------------------- | -------------------------------------- | --------------------------------------------------------------------- | -------------------------------- | ----------------- |
| No analytics/telemetry                 | ✅ (02a §1)                                         | ✅ no tracking SDKs (02b §1)           | ✅ (02c §1)                                                           | ✅ every request listed (02d §1) | ✅ **canon** (01) |
| Credentials stay local                 | 🟡 scrobble service creds held client-side (02a §3) | ✅ (02b §3)                            | 🟡 libsecret + **plaintext fallback** (02c §4.2)                      | ✅ (02d §3)                      | ✅ keychain (01)  |
| TLS verification not silently disabled | ❓                                                  | ✅ cert/CA import is explicit (02b §3) | 🟡 `trustServer` disables verify in HTTP **and** GStreamer (02c §4.2) | ❓                               | ❓ not audited    |

**Read:** Resonance wins A10 by canon; Nocturne's plaintext-password fallback
and blanket TLS bypass are the audit's sharpest security contrasts.

## A11 — Free software & distribution

| Feature                | Sonora                               | Naviamp                                     | Nocturne                  | Nori                            | Resonance                                              |
| ---------------------- | ------------------------------------ | ------------------------------------------- | ------------------------- | ------------------------------- | ------------------------------------------------------ |
| Licence                | 🟡 GPL-3.0 (copyleft)                | 🟡 GPL-3.0 + BASS exception (closed dep)    | 🟡 GPL-3.0                | 🟡 **AGPL-3.0** (source-on-use) | ✅ **MIT** (01)                                        |
| Distro/store packaging | ✅ Flatpak, nix, AUR, brew… (02a §1) | ✅ MS/Mac stores, Flatpak, DEB/RPM (02b §1) | ✅ Flatpak + AUR (02c §6) | ✅ releases + site (02d §1)     | ❌ Track C (01)                                        |
| CI runs in public      | ✅ 11 workflows (02a §2)             | 🟡 workflow files not enumerated (02b §2)   | ❌ none (02c §6)          | ❓                              | ❌ workflows exist, **never run** (no remote) (01, W9) |

**Read:** MIT + eventual F-Droid remains Resonance's structural A11 win; our
never-run CI is a self-inflicted gap Sonora proves is closable.

## A12 — Accessibility & i18n

| Feature            | Sonora                           | Naviamp                                           | Nocturne                                                       | Nori                        | Resonance                             |
| ------------------ | -------------------------------- | ------------------------------------------------- | -------------------------------------------------------------- | --------------------------- | ------------------------------------- |
| Localisation       | ✅ Fluent, 18 languages (02a §5) | 🟡 i18n leaks hardcoded English (#706, 02b §5)    | ✅ 13 languages, de/tr/zh stale (02c §6)                       | ❓ not audited (02d §5)     | ❌ **zero i18n** (01)                 |
| Accessibility      | ❓                               | 🟡 switches not exposed as toggles (#704, 02b §5) | 🟡 39 declarative labels, no live regions, untested (02c §3.4) | ❓                          | 🟡 a11y audited per DESIGN canon (01) |
| Keyboard/shortcuts | ❓                               | ❓                                                | ✅ full shortcut dialog (02c §3.4)                             | ✅ terminal client (02d §5) | 🟡 (01)                               |

## A13 — Design rigour

| Feature                  | Sonora                                   | Naviamp                           | Nocturne                                   | Nori                                                 | Resonance                                    |
| ------------------------ | ---------------------------------------- | --------------------------------- | ------------------------------------------ | ---------------------------------------------------- | -------------------------------------------- |
| Written design canon     | ❌ no DESIGN.md equivalent (02a §5)      | ❌ rich but undocumented (02b §8) | ❌ stock Adwaita + 239-line CSS (02c §3.2) | 🟡 one shared design, not codified as canon (02d §8) | ✅ **DESIGN.md v3 + enforcement tests** (01) |
| Component system in code | ✅ ~40 bespoke `ui/` components (02a §2) | ✅ 162 common UI files (02b §2)   | 🟡 Adwaita widgets (02c §3.2)              | ✅ `nori-look` (02d §5)                              | ✅ (01)                                      |

**Read:** A13 is Resonance's declared win — and it holds: none of the four
wrote their design down, let alone enforced it with tests.

## A14 — Platform integration

| Feature                       | Sonora                               | Naviamp                                                            | Nocturne                                     | Nori                                        | Resonance                                                          |
| ----------------------------- | ------------------------------------ | ------------------------------------------------------------------ | -------------------------------------------- | ------------------------------------------- | ------------------------------------------------------------------ |
| MPRIS / media keys            | ✅ `state/src/remote/mpris` (02a §4) | ✅ verified (02b §2, `linux-mpris-verification.md`)                | 🟡 shuffle/playlist actions stubbed (02c §8) | ✅ `mpris` crate (02d §2)                   | ✅ Linux MPRIS + Win SMTC / macOS `souvlaki` (CI pending)          |
| Android media session / Auto  | ➖                                   | ✅ Android Auto surface (#669 area, 02b §5)                        | ➖                                           | ✅ Android Auto + widgets (02d §5)          | 🟡 Media3 `MediaSessionService` in-repo (device pass pending)      |
| Home-screen widget            | ➖                                   | ❓                                                                 | ➖                                           | ✅ (02d §5)                                 | 🟡 Compact & expanded `AppWidgetProvider` in-repo (device pending) |
| Remote control / multi-device | ❓                                   | ✅ **Naviamp Connect** — J-PAKE, AES-GCM, threat-modelled (02b §6) | 🟡 D-Bus CLI + search provider (02c §8)      | ✅ remote + jam rooms + clock sync (02d §5) | ❌                                                                 |
| OS search integration         | ❓                                   | ❓                                                                 | ✅ GNOME Shell search provider (02c §8)      | ❓                                          | ❌                                                                 |

---

## Scorecard summary (states per axis, Resonance vs field)

| Axis                     | Resonance today                                  | Best competitor        | Gap?                                                   |
| ------------------------ | ------------------------------------------------ | ---------------------- | ------------------------------------------------------ |
| A1 Platforms             | 🟡 Desktop matrix (CI pending) + Android         | Naviamp / Nori ✅      | Win/macOS CI verification open                         |
| A2 Playback              | ✅ 10-band EQ, device profiles, buffer telemetry | Sonora / Nori ✅       | Visualizer absent; Rust CI pending                     |
| A3 Library scale         | ✅ FTS5                                          | Nori ✅                | No — but unmeasured                                    |
| A4 Offline               | ✅ outbox                                        | Nori ✅ (prefetch)     | Partial (download scheduling)                          |
| A5 Lyrics                | 🟡 server-only                                   | Nocturne / Nori ✅     | **Yes (synced/karaoke/providers)**                     |
| A6 Casting / Jukebox     | 🟡 Subsonic Jukebox Mode                         | Naviamp 🟡             | Chromecast / DLNA stay Track B                         |
| A7 Customisation         | 🟡                                               | Naviamp ✅ (5 layouts) | Yes (layouts, cover-art theming)                       |
| A8 Discovery             | ❌/🟡                                            | Nori ✅                | **Yes (mixes, stats view, smart playlists)**           |
| A9 Server compat         | ✅                                               | Sonora / Naviamp ✅    | Mostly parity; API-key auth missing                    |
| A10 Privacy              | ✅                                               | — (we win)             | Hold                                                   |
| A11 Licence/distribution | ✅ MIT                                           | — (we win)             | Hold; ship CI + packages                               |
| A12 a11y/i18n            | 🟡/❌                                            | Sonora ✅              | **Yes (i18n from zero)**                               |
| A13 Design rigour        | ✅                                               | — (we win)             | Hold                                                   |
| A14 Platform integration | 🟡 MPRIS/SMTC + Media3 in-repo                   | Naviamp / Nori ✅      | Physical-device Android verification open; remote = P3 |

**Where we lose today (hard evidence):** A5 lyrics, A8 discovery, A12 i18n,
A7 layout/theming breadth, physical-device Android verification (A14).
**Where we win and must not regress:** A10, A11 (licence), A13, A4 outbox.
