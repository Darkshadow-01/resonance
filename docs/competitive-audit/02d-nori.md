# Deliverable 3d — Nori FM: product & technical teardown

> Evidence base: source cloned 2026-11-28 (`norifm/nori` @ `4cce31d`, shallow),
> official site https://norifm.com/ + its docs pages, GitHub issues API (46 total
> / 10 open at audit time), repository `docs/developers/`. Tags: **OBSERVED**
> (file:line), **INFERRED**, **UNKNOWN**. App not run; the site's benchmark
> numbers are reported as **claims with their published methodology**, never as
> our measurements.

## 1. Product snapshot

|                 |                                                                                                                                                                                 |
| --------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Positioning     | "One player, every screen" — Navidrome/Subsonic library + YouTube Music + SoundCloud, on Android/TV, desktop, terminal, Android Auto, jailbroken iPod touch (web client in dev) |
| Licence / stars | **AGPL-3.0-or-later**, 53★, v1.1.1 (workspace version), actively pushed                                                                                                         |
| Privacy         | No account, no analytics; every network request listed in `/docs/privacy` (site claim; list not re-verified in this pass)                                                       |
| Business        | Free; in-app support link                                                                                                                                                       |

**Philosophy (OBSERVED README):** "One Rust core plays, queues and decides, and
each app only draws." Battery-first performance engineering is the brand — the
homepage leads with measured quiet-interval / CPU-share / thread-switch /
cold-launch numbers vs Symfonium, with method and raw results published.

## 2. Architecture

**Stack (OBSERVED `Cargo.toml`, `docs/developers/architecture.md`):** Rust
workspace of **~40 crates**, five groups:

1. **Clients** — Android (Kotlin/Compose + media3 service), desktop
   (**Slint** UI, vendored `i-slint-renderer-skia`), terminal (**ratatui**),
   iPod (Swift/UIKit over a C ABI), web (Svelte, in development, runs core in
   a Dedicated Worker + AudioWorklet).
2. **`nori-host`** — the session: one open profile owns its `Core` + `Engine`,
   saves the queue, runs remote/jams, syncs offline index, drives media
   controls (`architecture.md` §session).
3. **`nori-core` + domain crates** — `model`, `db` (SQLite **FTS5**), `settings`,
   `net` (request signing, Transport trait), `library`, `queue`, `transfers`,
   `lyrics`, `local`, `devices` (outputs + **AutoEQ**), `automix`, `covers`,
   `look` (colors from covers, themes), `remote`, `plugins`, `backup`, `perf`.
4. **`nori-engine`** — the whole player on its own thread: opens sources,
   fetches bytes, demuxes, stream cache (`Store`), offload, fills output ring.
5. **`nori-player`** — decode, sound chain, AutoMix transition planning; **no
   I/O**, so `pipeline.rs`/`sim.rs` run it end-to-end on a simulated output
   (architecture.md).

**Notable engineering details (OBSERVED):**

- **Vendored/forked codecs:** `vendor/symphonia-*` (flac, mp3, alac, vorbis)
  and `vendor/opus-rs` — Opus support Resonance's engine lacks (ADR-0005:
  symphonia 0.5.5 has no Opus codec).
- **uniffi JNI** bindings from a pinned main-branch revision for Android.
- Test-profile optimisations so the suite stays fast (`Cargo.toml`
  `[profile.test.package.*] opt-level = 2`); `dist` profile fat-LTO.
- **Testing: 2,420 `#[test]` functions** (grep count) incl. fuzzed AutoMix
  plans (`plan_fuzz.rs`), simulated-output pipeline tests, and a perf bench
  gated `#[ignore]` with a sound-digest equivalence check.

## 3. Backend & Subsonic/OpenSubsonic integration

- **Provider abstraction (OBSERVED `providers/subsonic/mod.rs`):** a `Provider`
  trait with `info/check/rules/configure/read/parse/write/sync/stream/
cover_address` — Subsonic, hosted, local, and **plugin-provided** sources
  implement the same shape (`providers/{subsonic,hosted,local,plugged}`).
- **Endpoints called (grep, `providers/subsonic/`):** `getIndexes`,
  `getMusicFolders`, `getMusicDirectory`, `getAlbum`, `getArtist`, `getArtists`,
  `getSong`, `getPlaylists`, `getPlaylist`, `createPlaylist`,
  `updatePlaylist`, `deletePlaylist`, `star`, `starred`, `unstar`,
  `scrobble`, `getRandomSongs`, `getSongsByGenre`, `getTopSongs`, `getGenres`,
  `getLyricsBySongId`, **internet-radio CRUD** (`create/
delete/getInternetRadioStations`), `createShare`, **`get/savePlayQueue`**,
  `getCoverArt`. Long requests are POSTed via OpenSubsonic `formPost`
  (`server.rs:22`).
- **Streaming quality is network-aware (OBSERVED `core/src/stream.rs`):**
  per-profile qualities for **wifi / mobile / download** (`saved_qualities`),
  a **second-address cap** that forces `format=opus` on metered/alternate
  paths, `resolve_now()` preferring a finished download over the stream, and
  stream cache keys of `id:bitrate+format`. This is the most sophisticated
  quality-of-service model of the four clients.
- **Auth:** token signing in `nori-net`; **OpenSubsonic API-key** path when
  configured (`core/src/lib.rs:74`) — key-auth instead of password, which
  Resonance does not support.
- **Scrobbling is client-direct and multi-backend (OBSERVED
  `core/src/scrobblers.rs`):** Last.fm (form signing with secret), ListenBrainz
  (token validation endpoint), Libre.fm — per profile. Resonance delegates all
  scrobbling to the server.

## 4. Audio engineering (the deepest of the four)

- **Burst playback (the battery story, OBSERVED `engine/src/ahead.rs`):**
  upcoming songs are fetched **whole to disk** in one burst on a short-lived
  thread "while the network is awake anyway", with take-over semantics so no
  byte is fetched twice; the engine then sleeps. `offload.rs` hands compressed
  packets **to the phone's DSP for decoding** (Android AudioTrack offload),
  gapless joins per format with encoder delay/padding told per song, ReplayGain
  and fades applied as volume (never re-encoded), plus a watchdog that detects
  a stalled DSP via both frame counts. This is a real, code-level explanation
  of the site's "CPU sleeps between bursts" claim — **OBSERVED mechanism, site
  numbers remain their measurements**.
- **AutoMix (OBSERVED `player/src/automix/`):** production DSP — onset /
  low-band onset / power / voice share / centroid / chroma analysis at 86
  frames/s, tempo + beat tracking, structure detection, loudness blocks,
  time-stretch & pitch-shift (`nori-stretch`), a transition planner the engine
  asks, a persisted analysis store in the DB, and even `neural.rs` + fuzzed
  plan tests. Beat-matched DJ transitions, not a crossfade.
- **EQ + AutoEQ + per-output profiles:** `nori-devices` (outputs, AutoEQ —
  site claims ~6,000 headphone curves; curve data not verified in this pass:
  **UNKNOWN**), per-output sound profiles (speaker/BT/USB).
- **Gapless, crossfade, loudness/ReplayGain:** shipped (site; gapless is
  implied by the offload join semantics in `offload.rs` — mechanism observed,
  aural verification not done).
- **Casting:** `engine/src/cast/` + `sink-protocol` — a **`no_std` frame
  protocol for cast sinks' firmware** (`architecture.md`), i.e. they designed
  their own deep cast path rather than wrapping Chromecast defaults.

## 5. UI / UX teardown

- **One design, five clients:** "Nori Seasons" design system shared across
  Android/desktop/terminal/iPod/web (README) — `nori-look` (colors extracted
  from covers, themes).
- **IA (site + crates):** Home (quick picks, mixes) · library (albums/artists/
  songs/genres with **metadata filters** — issue #186 asks for more) · search
  (instant local results; provider results after a pause — "octo-fiesta" is
  their codename for the provider-result search pass, INFERRED from site copy
  - `library/search.rs`) · mixes (on-device taste model) · stats · smart
    playlists (rules) · downloads/offline · lyrics (word-synced, 11 services
    raced — `lyrics/src/services.rs` lists NetEase, Kugou, LRCLIB-class mirrors,
    BetterLyrics, iTunes/TTML, LyricsPlus mirrors, Unison…) · settings ·
    devices/remote/jam screens.
- **Terminal client** with cover art (kitty/sixel/iTerm2) — unique in the
  arena; **Android TV, widgets, Android Auto** supported.
- **Remote + jam (`core/src/remote.rs`):** relay-based cross-device control
  with active-device mirroring, **clock sync** (burst of time exchanges then
  quarter-minute ticks so the shown playhead matches what's heard elsewhere),
  LAN door for nearby devices, and **jam rooms** — guests join by link/QR,
  queue ops with roles/refusals on the wire.
- **i18n/accessibility:** not audited in this pass (**UNKNOWN**).

**Screenshots:** `/tmp/opencode/audit/nori/shots/` — look-android, look-desktop,
look-terminal, look-androidauto, look-ipod, lyrics, search, mixes, stats,
downloads.

## 6. Plugin system (unique)

`docs/developers/plugins.md`: **WASM components** (WIT `nori:plugin`), one
`plugin.wasm` file, manifest declares hosts/settings/rows/permissions, install
sheet shows what it can reach. Extension points: `provider` (full music
sources — YouTube Music and SoundCloud ship this way), `sound-stage` (DSP
steps), `preparation`, `automix`, `deciders` (shuffle/autofill/gain),
`slots`, `device-control` (Sony/Soundcore headphones), `lyrics`, `scrobbler`,
`notification`, `hooks`, `lifecycle`. Repos: nori's own or one you trust.

## 7. Community feedback (46 issues total, 10 open at audit)

Mostly small: web-via-Docker (#190), CJK glyph/icon bug (#189), metadata-filter
browsing (#186), JSON responses (#185, closed), proxy per provider (#174,
closed), Last.fm scrobble (#163, closed), AutoMix DJ/party profiles (#144,
closed). High close-rate, solo-maintained — bus-factor risk (INFERRED).

## 8. Verdict

**Best at:** audio engineering depth (burst prefetch + DSP offload + AutoMix
DSP + network-aware quality), the "one core, many thin clients" architecture
(most literally aligned with Resonance's ADR-0011 direction), plugin
extensibility, perf methodology discipline, terminal client, per-output
profiles.

**Weak vs Resonance:** AGPL-3.0 (any shipped derivative must publish source —
a licence incompatible with Resonance's MIT relicensing ambitions); small
community/bus factor; no written design canon with enforcement tests (design
is shared but undocumented in-repo as canon — INFERRED); UI surfaces fewer
than Naviamp (no cast UI yet beyond the sink protocol work; no CarPlay).

**Top ideas worth adopting:**

1. **Network-aware stream quality** (wifi/mobile/download + metered opus cap)
   — Resonance has only one global bitrate cap.
2. **Download-first playback** (`resolve_now` prefers finished downloads) —
   Resonance checks download status too, but Nori's is a single resolve seam.
3. **Direct multi-backend scrobbling per profile** — optional complement to
   server-side scrobbling.
4. **Burst prefetch of upcoming tracks to disk** — Resonance's engine fetches
   range-by-range; whole-song prefetch would cut per-track latency.
5. **Per-output sound profiles + AutoEQ curves** (`nori-devices`).
6. **Stats screen** (site `/captures/stats.webp`) — Resonance has raw
   play_counts but no dedicated stats view.
