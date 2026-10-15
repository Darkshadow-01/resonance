# Reference recon: NaviBeat (Apple + Linux + Windows, Android beta)

Clean-room: features and architecture observed from public sources. Described in
our own words. **No assets, copy, code or identifiers may ship.** Any captures
stay gitignored under `replica/screens/`.

Date: 2026-10-15 · Reconned for: the 60-day "better versions" pass (Track A).

## Sources

| #   | source                   | URL                                          | notes                                                    |
| --- | ------------------------ | -------------------------------------------- | -------------------------------------------------------- |
| 1   | NaviBeat feature page    | https://navibeat.app/features                | "every feature, one page" — the fullest single inventory |
| 2   | NaviBeat for Linux repo  | https://github.com/nenadjokic/navibeat-linux | Linux feature list + install matrix + `--tui`            |
| 3   | Navidrome apps directory | https://www.navidrome.org/apps/              | platform / licence / one-line positioning                |
| 4   | NaviBeat mixes plugin    | https://github.com/nenadjokic/navibeat-mixes | server-side generated mixes (Navidrome plugin)           |

## What it is

A proprietary, paid (USD 5.99 universal) native player: five Apple apps + CarPlay
written in Swift, a **separate** Linux build, a **separate** Windows build, and an
Android build in closed beta. Twelve languages. No backend, no analytics.

**Core feel:** a feature-maximal "everything client". It wins by covering almost
every surface (TV, watch, car, terminal) and by shipping things no other client
has (Rockbox sync, library write-back) — not by restraint.

## Platform & distribution model (the part that matters to us)

- **Apple**: one Universal Purchase across iPhone / iPad / Mac / tvOS / watchOS + CarPlay.
- **Linux**: free, **`apt` / `dnf` / `pacman` repos + AppImage**, x86_64 **and arm64**.
  "Carries its own Java and VLC so there is nothing to install" — it bundles its
  runtime and media stack. **We deliberately do not copy this**: our audio core is
  Rust, statically linked, no Java, no VLC, using the webkit2gtk already present.
- **Windows**: paid, five-day trial.
- **Android**: closed beta on Google Play.
- Plus a `--tui` terminal client (headless server / Raspberry Pi over SSH) and
  command-line control so a script or a local assistant can start playback.

## Feature inventory

### Player / audio path

- **Time-synced lyrics** with optional **word-by-word karaoke**; optional online
  lookup (lrclib) when the server has none — off until enabled.
- **10-band EQ** (32 Hz–16 kHz, ±12 dB), **ReplayGain**, **crossfade**.
- **AutoMix**: endless playback when the queue runs out.
- Quality badge (codec / bitrate) that can be switched off; the time control
  toggles remaining ↔ total.
- Continue where you left off: resume partway through or start over.
- **Lossless start optimisation** (duration read from the first bytes, not by
  scanning the file) and a queue that is not rebuilt at track boundaries — so
  seamless albums stay seamless.

### Library

- Home: Featured Album hero, Quick Play (shuffle mix / random album / favourites
  / random artist), Most Played, "Made for You" (Time Machine, Year in Review),
  smart shelves (On This Day, Because You Listened, Replay, Discover Mix),
  Your Mixes, Your Last.fm.
- Artists (**discography grouped by release type**, All Songs, correct same-year
  ordering from release date), Albums, Songs, Genres (**tree built from tags**),
  Playlists (+ folders, animated covers), Favourites, Recently
  Added / Played / Released, Internet Radio, **Directories** (folder browse),
  full-text search including lyrics of downloaded songs.
- **Multi-library**: All Libraries, one, or a subset — filtered on the server.
- **Classical**: works group their movements in order **without MOVEMENT tags**,
  recovering the parent work from titles/tags.
- **Library Doctor**: reads the library and finds split albums, unmarked
  compilations, duplicate track numbers, missing covers, damaged tag text and
  duplicate imports. Every change is reviewed, then written; **every write can be
  undone** from Write History. Check + Undo free; write-back is a paid unlock.
- Appears On shelf (computed in-app, the server does not return it); label and
  genre as links; explicit "E" badge on rows/headers/lock screen.

### Playback targets & integration

- **UPnP / DLNA casting** with per-device **format negotiation** (asks the device
  what it decodes instead of assuming).
- **NaviSyncRock**: sync songs/albums/artists/playlists to a Rockbox iPod; format
  and bitrate chosen or original untouched; **server** transcodes; artwork
  re-encoded for old hardware; `.m3u8` written correctly; device plays sync back.
  Paid add-on on Mac, **free on Linux**.
- Media keys + MPRIS; always-on-top mini player; window size/position memory.
- **Queue handoff** between devices through the server's play queue ("continue on
  this device" — and the other device pauses itself).
- Crossfade works for downloads and (once fully buffered) for streams.

### Offline

- Download songs / albums / playlists / **whole artists**; **Prefer Downloaded
  Music** (play the local copy even while online); **Offline Mode** (browsable,
  non-downloaded items dimmed rather than hidden).
- Concurrent-download control; **LRU cache size limit**; download queue with live
  speed, history and **one-tap retry**; "keep streamed songs" quietly.
- Artwork and metadata are cached with the audio, so the library **browses**
  offline as well as plays.

### Stats & services

- Listening stats: **24-hour clock**, **weekday heatmap**, top artists/albums/songs
  with a week/month/year switcher; Recent Plays timeline.
- **Server Health**: how completely the server returns artist images, lyrics, art.
- Last.fm and **ListenBrainz** (including a self-hosted instance); scrobbles routed
  **through the server**, never straight from the app.
- Server-side **mixes plugin**: up to 23 generated playlists, published as ordinary
  server playlists so every client sees them, rotating weekly.

### Patterns worth copying (process, not features)

- **Diagnostics off by default**, with a switch per area (Playback, Downloads,
  Artwork, Scrobbling, Watch, Server, Library), plus "record everything"; the
  server address and username are redacted before export.
- **Accent colour system**: 6 presets + picker + hex, foreground that flips
  black/white automatically, gradient that follows the choice — amber is the
  shipped default.
- **Document the limit** rather than hide it (per-platform download paths, what
  breaks over AirPlay-style transports).

## What we take / skip / where we beat

**Take (as patterns):** the shape of the quality ladder + an honest "what is
actually playing" badge; per-area consent defaults; the "document the limit"
habit; queue handoff over the server play queue (Subsonic `getPlayQueue` /
`savePlayQueue` — we already have that API surface); playback speed and
continue-where-you-left-off; the **undo-first** model behind Library Doctor;
the classical work-grouping idea (post-deadline — it is genuinely deep).

**Skip (depth-over-breadth cut list — ticketed, not lost):** Rockbox sync, the
`--tui` terminal client, Library Doctor **write-back**, CarPlay/Duo equivalents,
12 languages (we ship 2–3), generated server-side mixes (requires maintaining a
Navidrome plugin).

**Where we beat it:** NaviBeat is **three codebases** — Swift for Apple, its own
Java + VLC for Linux, Kotlin for Android. We are **one Tauri codebase with a
single native Rust audio core** across desktop and Android, so a fix or a feature
lands once. And we keep audited contrast/finish gates: no client in the 102-app
directory documents measurable accessibility the way `DESIGN.md` plus the
enforcement tests do.
