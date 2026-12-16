# Deliverable 3a — Sonora HQ: product & technical teardown

> Evidence base: source cloned 2026-11-28 at `sonorahq/sonora` HEAD `a75baba`
> (shallow, blob-filtered), official site https://sonorahq.org/, GitHub API issue
> sample (82 open issues), repository docs. Claim tags: **OBSERVED** (file:line),
> **INFERRED**, **UNKNOWN**. No app was run; no performance was measured by us.

## 1. Product snapshot

|                   |                                                                                                                                                  |
| ----------------- | ------------------------------------------------------------------------------------------------------------------------------------------------ |
| Positioning       | "A native, familiar music streaming client" — one app for Spotify, Apple Music, YouTube Music, Tidal, Deezer, Jellyfin, Subsonic and local files |
| Version / licence | v0.50.3, GPL-3.0-or-later (workspace `Cargo.toml`)                                                                                               |
| Repo / activity   | 3.1k★, pushed 2026-11-28 (actively developed), 109 open issues at audit time                                                                     |
| Platforms         | macOS, Linux, Windows (site install section)                                                                                                     |
| Business          | Free; donation links (Ko-fi); unsigned macOS builds with self-updatating DMG                                                                     |

**Philosophy (OBSERVED):** native everything — no Electron, no webview. The
README's anti-piracy statement and the `widevine` crate show a project that
integrates _with_ commercial services under their rules rather than around them.

## 2. Architecture

**Stack (OBSERVED):** Rust, edition 2024, workspace of **32 crates**
(`crates/*`). UI is **GPUI** — Zed's UI framework, pinned to a Sonora fork
(`Cargo.toml:71` `gpui = { git = "…/sonorahq/gpui" }`). No web technologies
anywhere in the app shell.

Crate map (selected):

| Crate                                                                                     | Role                                                                                                                                      |
| ----------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| `sonora`                                                                                  | binary/shell                                                                                                                              |
| `views` (1,694 LOC) + `ui` + `router`                                                     | screens, ~40 reusable components, typed navigation                                                                                        |
| `state`                                                                                   | app state entities: playback, queue, downloads, equalizer, pins, devices, outputs, lyrics, discord, remote (= OS media controls), network |
| `logic`                                                                                   | queue state machine, lyrics, station (radio)                                                                                              |
| `subsonic`, `jellyfin`, `plex`, `spotify`, `tidal`, `deezer`, `youtube`, `apple`, `local` | one crate per provider — **provider isolation is the core architectural bet**                                                             |
| `sound` + `engine`                                                                        | audio pipeline (rodio fork + cpal + symphonia)                                                                                            |
| `scrobble`                                                                                | direct Last.fm / Libre.fm / ListenBrainz / Maloja / TealFM clients                                                                        |
| `lyrics` + `lyric-sources`                                                                | lyrics providers layered over server lyrics                                                                                               |
| `storage`                                                                                 | rusqlite persistence                                                                                                                      |
| `i18n`                                                                                    | Fluent localisation                                                                                                                       |
| `widevine`                                                                                | DRM (YouTube Music playback)                                                                                                              |
| `soloist`                                                                                 | Spotify playback (librespot-class)                                                                                                        |

**State management (INFERRED from `state/` structure):** GPUI entities +
`Global` singletons (e.g. `Router` is a `Global`, `router/src/lib.rs:438-448`);
navigation is a typed enum tree (`Screen`, `Destination`, `SettingsPage`,
`LibraryTab` — `router/src/lib.rs:94-163, 164+`). State is split into focused
entity modules rather than one store — comparable to Resonance's services/stores
split but with the compiler enforcing the boundaries.

**Testing (OBSERVED):** 582 `#[test]` functions across crates (grep count,
2026-11-28); a canned-HTTP test double in `subsonic/src/client.rs:2177+`
records every endpoint asked (used to prove paging behaviour). **CI: 11 GitHub
workflows** (`release`, `nightly`, `ci`, `flatpak-bundles`, `nix`, …) — i.e.
Sonora's CI demonstrably runs in public, unlike Resonance's (which has never
run — no remote).

## 3. Backend & Subsonic integration

- **Protocol:** `v=1.16.1`, `c=sonora`, `f=json`, token auth (`u`,`t`,`s`);
  cover URLs are signed **once at sign-in** with a fixed token/salt pair and
  reused (`subsonic/src/auth.rs:13-38`, test fixture at `client.rs:2087`).
- **Endpoints observed in source:** `search3` (also used as "list everything"
  with an empty query, `client.rs:947-955`), `getAlbumList2`, `getStarred2`,
  `getSimilarSongs` (radio), `getRandomSongs`, `getGenres`, `getSongsByGenre`,
  `getTopSongs`, `getMusicFolders` (**multi-library**), `getPlaylists`,
  `createPlaylist`, `scrobble` (both now-playing `submission=false` and
  permanent, `client.rs:1003-1036`), OpenSubsonic `getLyricsBySongId`
  (`client.rs:1921-1930`). Wire layer comes from the community `opensubsonic`
  crate plus Sonora's own `client.rs` (4.4k lines).
- **Smart playlists are client-built:** `create_smart_playlist(name,
&SmartRules)` (`client.rs:1162`) — rules authored in the client. Contrast:
  Resonance deliberately never evaluates rules locally (`subsonic_client.rs:1676`).
- **Streaming negotiation:** `Transcode { codec: Option<Codec>, bitrate:
Option<u32> }` where `Codec ∈ {mp3, opus, aac}` and `default()` leaves **both
  choices to the server** (`music/src/lib.rs:609-646`); bitrate ladder
  320/256/192/160/128/96/64 (`lib.rs:634`). `open_stream` maps this to
  `maxBitRate`/`format` query params (`client.rs:1890-1915`). **Default =
  original/un transcoded** — same philosophy as Resonance's `format=raw`.
- **Scrobbling is client-direct** — five backends ship in `crates/scrobble/`
  with their own API implementations (audioscrobbler 2.0, ListenBrainz REST,
  Maloja…). Resonance instead scrobbles _through the server_ (Navidrome then
  forwards to Last.fm/ListenBrainz): Sonora's way works even on servers with
  no scrobble config, but ships its own credentials/keys story.

## 4. Audio engineering

- **Pipeline:** rodio (pinned git fork) + cpal 0.18 + symphonia 0.5.5 with a
  broad codec feature list (`Cargo.toml:188-211`, `sound/Cargo.toml:18-20`).
  Modules: `decode`, `trim` (gapless trimming), `mp4`/`aac` (container quirks),
  `ranged` (HTTP range streaming), `equalizer/`, `spectrum/` (visualizer),
  `sink`, `stream`, `output/`.
- **Gapless:** OBSERVED `sound/src/sink.rs:127` ("…after a gapless join") and
  `trim.rs` — a real gapless join with container-aware trimming.
- **Equalizer:** a first-class state entity with **per-output device rules** —
  "It follows the output the sound plays on and plays the sound that output's
  device rule names" (`state/src/equalizer.rs:25-50`): built-in presets,
  named profiles, an "unnamed profile", 50-step undo, glided curve/tone edits,
  clip warning tied to volume, and rules keyed per output ("speaker vs BT vs
  USB" is exactly Resonance's missing per-output profile idea, plus EQ).
  Band count not captured in this pass (**UNKNOWN** — `state/src/equalizer.rs`
  struct fields only).
- **Outputs/devices:** `state/src/outputs.rs`, `devices.rs` — output selection
  with device rules; issue #1238 asks for Sonos discovery, #995 for Google
  Cast → both still open, i.e. **no casting yet**.
- **Visualizer:** `sound/src/spectrum/` (OBSERVED).
- **Transcoding is a user choice**, not an automatic fallback: Resonance's
  three-way raw/cap/fallback scheme is narrower but more conservative.

## 5. UI / UX teardown

**IA (OBSERVED `router/src/lib.rs:94-163` + `views/src/screens/`):**
Home · Search · History · Songs · Albums · Playlists · Artists (the seven
`Screen`s) + detail screens (`artist`, `detail`, `genre`, `song`, `login`,
`user`), an `equalizer` screen, `settings` (6 tabs / 16 pages),
`fullscreen` player and a `workspace` shell (split view — Resonance has no
split view).

**Visual identity:** "Adaptive themes" (optional), themes + fonts + icon packs,
transparency/blur, Discord rich presence (site feature list). Components in
`ui/` are numerous and specific (`deck`, `flight`, `glide`, `lattice`,
`level_meter`, `pin`, `palette`…) — a bespoke design system in code, but
**without a written canon** (no DESIGN.md equivalent in the repo root —
INFERRED from file listing). Resonance's documented+enforced canon remains
differentiated here.

**Screenshots:** `/tmp/opencode/audit/sonora/shots/` (official README/site
captures — album view with lyrics panel, artist view with queue, light theme
full-screen lyrics).

**Interaction strengths to note:** lyrics panel open beside the album view;
queue as a side panel; full-screen synced lyrics in light theme; equalizer with
presets; history screen (listening log) as a first-class nav entry.

**i18n:** Fluent (`i18n/src/lib.rs`), 18 languages / 1,405 strings claimed on
the site (OBSERVED site; string count not independently verified).

## 6. Community feedback (82 open issues sampled, GitHub API 2026-11-28)

Recurring themes: **lyrics** (provider choice, translation, manual matching,
save-for-local — #1801/#1214/#1127/#1096), **star ratings** (#1493 — Resonance
already ships ratings), **stats page** (#1168 — Resonance ships play stats),
**casting** (#1238 Sonos, #995 Cast), **radio/stations** (#1586/#1359),
**hi-res/bitrate badges** (#1607), **packaging** (nix/Fedora/Scoop), and UI
wishes (floating mini-player #1065, touch #1138, gamepad #1156). One real bug
theme: `.mp4` wrong duration (#1326) — the same MP4 container class of issue
Resonance hit (CHANGELOG 19c under-declared length).

## 7. Verdict

**Best at:** native multi-provider architecture with per-provider crate
isolation; EQ with per-output device rules (strongest EQ story of the four);
direct multi-backend scrobbling; i18n maturity; UI polish breadth (themes,
workspace split view); 11 working CI workflows.

**Weak vs Resonance:** no written/enforced design canon; scrobbling depends on
client-held service credentials rather than the server; no local-first offline
outbox story visible (downloads exist but cross-device mutation durability is
**UNKNOWN**); smart-playlist rules live client-side (server-authority trade-off
differs); GPL-3.0 (Resonance is MIT — matters for reuse direction).

**Top ideas worth adopting (detail in Deliverable 9):**

1. Per-output EQ/device rules (`state/src/equalizer.rs`) — Resonance has the EQ
   engine but no UI and no per-device profiles.
2. Fluent-style i18n from day one — Resonance has zero i18n.
3. Workspace split view + fullscreen player shells (`views/src/shells/`).
4. Adaptive download pacing (2 concurrent, exponential rest, ease-in —
   `state/src/downloads.rs:1-30`) vs Resonance's fixed concurrency.
5. History screen as a nav destination (listening log).
