# Deliverable 3c — Nocturne: product & technical teardown

> Evidence base: workstream-C audit of source cloned 2026-11-28
> (`Jeffser/Nocturne` @ `36363fbe`, 2026-11-16, shallow) plus GitHub API
> (466★ · 69 open issues · 30 contributors), Flathub appstream metadata,
> and https://jeffser.com/nocturne/. Tags: **OBSERVED** (file:line),
> **INFERRED**, **UNKNOWN**. App not built or run; no performance measured by us.

## 1. Stack & architecture

### 1.1 Technology stack

| Layer                    | Choice                                                                                                                                                                                                                     | Evidence                                                                                                                                                                                                                                                                                                                                                                                           |
| ------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Language                 | Python, 71 files / **13,624 LOC** (src), no explicit version pin                                                                                                                                                           | OBSERVED `find src -name '*.py'` count; meson.build has no `python` requirement. Type-hint `track_id: DbusObj \| None` requires **Python ≥ 3.10** (OBSERVED `src/widgets/playing/player.py:173`). Runtime interpreter comes from `org.gnome.Platform//51` (OBSERVED `com.jeffser.Nocturne.yml:3-4`) → INFERRED Python 3.13/3.14-class; exact version UNKNOWN without inspecting the runtime image. |
| UI toolkit               | GTK4 + libadwaita (`gi.require_version('Gtk','4.0')`, `'Adw','1'`), Blueprint UI files (47 `.blp`, 5,215 lines), `Gly` (Python GLib/GObject helper) and `Xdp`/`XdpGtk4` (portal) required                                  | OBSERVED `src/main.py:24-30`                                                                                                                                                                                                                                                                                                                                                                       |
| Min display              | `display_length ≥ 360`, keyboard/pointing/touch controls recommended                                                                                                                                                       | OBSERVED `data/com.jeffser.Nocturne.metainfo.xml.in:38-46`                                                                                                                                                                                                                                                                                                                                         |
| libadwaita features used | `Adw.Dialog`, `Adw.NavigationPage/NavigationView`, `Adw.Breakpoint`, `Adw.BottomSheet`, `Adw.SidebarItem`, `Adw.Spinner`, `Adw.AlertDialog`, `Adw.PreferencesDialog`                                                       | OBSERVED e.g. `src/window.py:28,34`, `src/ui/window.blp:9-14`, `src/widgets/pages/welcome.py:9`. INFERRED: `Adw.Spinner` needs libadwaita ≥ 1.6 and `Adw.SidebarItem` ≥ 1.7, so the GNOME 51 runtime's libadwaita is assumed; not verified against a version file.                                                                                                                                 |
| Audio                    | GStreamer `playbin3` + custom `audio-filter` bin                                                                                                                                                                           | OBSERVED `src/widgets/playing/player.py:252,287-333`                                                                                                                                                                                                                                                                                                                                               |
| Networking               | `requests==2.34.2` with a shared `HTTPAdapter(pool_maxsize=35, Retry(total=3, backoff=1, status_forcelist=[429,500,502,503,504]))`                                                                                         | OBSERVED `src/integrations/base.py:8,161-170`, `requirements.txt`                                                                                                                                                                                                                                                                                                                                  |
| Local storage            | **SQLite ×2**: per-integration `…/integrations/<GType>/database.db` and shared `cache_database.db` (image blobs); legacy/JSON files for local playlists & queue                                                            | OBSERVED `src/integrations/sql_instance.py:7-10,43-46`, `src/integrations/base.py:198-213`                                                                                                                                                                                                                                                                                                         |
| Secrets                  | libsecret (`Secret.password_store_sync`) with **plaintext fallback** `~/.config/com.jeffser.Nocturne/pass.txt` if the Secret service errors                                                                                | OBSERVED `src/integrations/secret.py:15-27`, `src/constants.py:221`                                                                                                                                                                                                                                                                                                                                |
| Other deps               | `colorthief`+`pillow` (palette extraction), `tinytag` (local tags), `pydbus`, `mpris-server` (**built from Jeffser's own fork wheel**, `mpris_server-0.10.0` from `github.com/Jeffser/mpris_server`), `emoji`, `Unidecode` | OBSERVED `requirements.txt`, `com.jeffser.Nocturne.yml` modules                                                                                                                                                                                                                                                                                                                                    |
| Platform                 | Flatpak only officially (Flathub), AUR official; `--share=network --socket=pulseaudio --device=dri --socket=wayland/fallback-x11`                                                                                          | OBSERVED `com.jeffser.Nocturne.yml:5-12`, `SECURITY.md`, `README.md`                                                                                                                                                                                                                                                                                                                               |

### 1.2 Architecture

- **Integration abstraction (the core idea):** abstract `Base` GObject (`src/integrations/base.py:136`) with six concrete backends discovered by subclass reflection: **Navidrome (external OpenSubsonic), NavidromeIntegrated (self-managed server), Jellyfin, Bandcamp (beta, Subsonic-protocol shim), Local files, Offline (downloads)** — OBSERVED `src/integrations/__init__.py:17-24`, `src/widgets/pages/welcome.py:15`.
- **Does it require Navidrome?** **No.** The site's wording is about the _optional managed instance_: `NavidromeIntegrated` spawns a local Navidrome binary with `ND_MUSICFOLDER=<library>` via `subprocess.Popen` and terminates it on logout (OBSERVED `src/integrations/navidrome.py:778-803`). The external-server login copy is explicit: _"Connect to an OpenSubsonic server like Navidrome"_ (OBSERVED `src/integrations/navidrome.py:16-21`). A plain Subsonic server works for the core endpoints; OpenSubsonic-only endpoints degrade (see §4). **Confidence: high.**
- **State management:** every library object is a GObject model (`Album/Artist/Playlist/Song`) kept in `integration.loaded_models` (dict), mutated via `update_data(**kwargs)` which only `set_property`s changed values → widgets bound with `connect_to_model` update reactively (OBSERVED `src/integrations/models.py:23-35`, `base.py:240-257`). Queues are `Gio.ListStore` of `Gtk.StringObject` (OBSERVED `player.py:273-275`). Settings are GSchema (`com.jeffser.Nocturne`, 76 keys: `data/com.jeffser.Nocturne.gschema.xml`).
- **Threading model:** every action runs on a fresh daemon thread (`window.py:120-132`), integration network work goes through a class-level `ThreadPoolExecutor(max_workers=30)` (`base.py:158`), results marshalled back with `GLib.idle_add`; a widget-unroot auto-disconnect hack guards against orphaned-widget snapshot crashes (long comment, `base.py:266-291`).
- **Caching strategy (the marketing claim "keeps cache information of most elements" resolved):**
  1. `CacheManager` — in-memory request/result de-dup with **5 s permanence**, 20 s wait timeout, thread-safe (OBSERVED `base.py:69-133`). Its `cache_manager` is a _class attribute on `Base`_, i.e. one shared cache for all integrations (OBSERVED `base.py:183`).
  2. Cover art persisted as BLOBs in `cache_database.db` keyed `(integration, model, size)` (OBSERVED `base.py:293-317`).
  3. Per-integration SQLite tables: `playlist_resume`, `playback_scrobble`, `lyrics` (+ integration-specific `stars/radios/ratings/scrobble`) — full table list observed: `images, lyrics, playback_scrobble, playlist_resume, radios, ratings, scrobble, stars` (OBSERVED `base.py:215-234`, grep of `INTO <table>`).
     **No persistent library-metadata cache exists** (no songs/albums/artists tables) → INFERRED: every launch re-fetches library metadata from the server; this matches open issues _"application always starts empty"_ (#93) and _"nocturne quickly fills up all the ram"_ (#92). **Confidence: high (schema is exhaustive).**
- **Background/periodic work:** position polled every 64 ms (`player.py:354`), playback-report every 10 s and playtime counter every 1 s while playing (`player.py:540-542`), cover-art and metadata fetches on the thread pool, download queue as a `ListStore` with per-row progress (`containers/download_row.py`).
- **Offline behavior:** manual, not automatic — an `Offline` integration that simply points `libraryDir` at `DOWNLOADS_DIR` (OBSERVED `local.py:697-716`); downloads fetched via `/rest/download` with progress into `DOWNLOAD_QUEUE_DIR` then moved (OBSERVED `navidrome.py:661-684`). **No `GNetworkMonitor` usage anywhere** (grep negative) → INFERRED: no auto offline-mode switch, no connectivity-triggered reconnection. UNKNOWN: how playback behaves on network loss beyond §5 error handling.

**Section confidence: high** (all claims from source).

---

## 2. Feature inventory (with evidence)

| Feature                                                                                                                       | Status                                                                     | Evidence                                                          |
| ----------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------- | ----------------------------------------------------------------- |
| Servers: OpenSubsonic/Navidrome, managed Navidrome, Jellyfin, Bandcamp (beta), local files, offline                           | Yes                                                                        | `integrations/__init__.py`, `welcome.py:15`                       |
| Library browsing: albums (All/Random/Favorites/Recently Added/Recently Played/Most Played), artists, songs, radios, playlists | Yes                                                                        | `constants.py:407-510`                                            |
| Homepage with configurable carousels + counts (`n-*-home` settings)                                                           | Yes                                                                        | `home.py:44-66`                                                   |
| Queue: play now / next / later, drag reorder, multi-select toolbar, disc indicators                                           | Yes                                                                        | `song/queue.py`, `window.py:299-305`, `album/page.py:11`          |
| **Autoplay** (auto-extend queue)                                                                                              | Yes — `getSimilarSongs` of dominant artist, falls back to `getRandomSongs` | `actions.py:195-230`, `player.py:488-499`                         |
| Playback modes: consecutive / repeat-all / repeat-one (no "shuffle mode" — shuffle is per-queue action)                       | Yes                                                                        | `player.py:430-484`, `playback_mode_button.py`                    |
| **Gapless playback**                                                                                                          | Mechanism present (see §5)                                                 | `player.py:285,620-625`                                           |
| Crossfade                                                                                                                     | **No**                                                                     | grep `crossfade` → only UI revealer transitions (`home.py:53`)    |
| 6-band equalizer + presets (`flat`, `clarity`, …)                                                                             | Yes                                                                        | `player.py:290-300`, `actions.py:232-240`                         |
| ReplayGain (track/album, rgvolume+rglimiter, user toggle)                                                                     | **Yes**                                                                    | `player.py:303-307,772-785`; pref `use-gain` `preferences.blp:26` |
| ReplayGain pre-amp                                                                                                            | No (open request #276)                                                     | —                                                                 |
| Audio visualizer (GStreamer spectrum → GTK DrawingArea, several modes)                                                        | Yes                                                                        | `player.py:310-322`, `spectrum.py`                                |
| Lyrics: server → LRCLIB cascade, synced LRC display, word-by-word simulation, manual editor                                   | Yes                                                                        | §4.3                                                              |
| Scrobbling: server `scrobble`, ListenBrainz, local monthly play counts                                                        | Yes                                                                        | §4.4                                                              |
| Favorites (star) for songs/albums/artists + 0–5 ratings                                                                       | Yes                                                                        | `navidrome.py:351-371,640-648`                                    |
| Server-owned playlists CRUD (create/update/delete/reorder)                                                                    | Yes                                                                        | `navidrome.py:606-638`                                            |
| Internet radio: list/create/update/delete + M3U playlist resolution                                                           | Yes                                                                        | `navidrome.py:564-604,77-93`                                      |
| Downloads + offline mode, progress queue                                                                                      | Yes                                                                        | `actions.py:855+`, `containers/downloads_queue_button.py`         |
| MPRIS (full D-Bus, position/seek/metadata)                                                                                    | Yes, but **shuffle & playlists stubbed**                                   | `player.py:21-237` (TODOs at 201,214-219)                         |
| Discord Rich Presence (raw socket impl, cover-art share)                                                                      | Yes                                                                        | `discord_rpc.py`, pref `discord-rpc-enabled`                      |
| GNOME Shell search provider + `nocturne --search` CLI + full CLI remote control over D-Bus                                    | Yes                                                                        | `main.py:45-64,238-275`, `data/*SearchProvider*`                  |
| Pop-out mini window (Ctrl+P), fullscreen player, sidebar player, bottom-sheet footer                                          | Yes                                                                        | `popout_window.py`, `window.py:397-422`                           |
| Monthly "**Nocturne Playback**" recap (auto top-songs of last month)                                                          | Yes                                                                        | `window.py:239-262`, `actions.py:173-193`                         |
| Session/queue restore on launch (`restore-session`, `getPlayQueue`)                                                           | Yes                                                                        | `main.py:152-153`, `player.py:640-659`                            |
| Multi-library selection (`getMusicFolders`, `library-ids`)                                                                    | Yes                                                                        | `navidrome.py:104-106,186`                                        |
| Max-bitrate selection (64/128/192/320/original)                                                                               | Yes                                                                        | `constants.py:396-402`, `navidrome.py:96-100`                     |
| Video/music file playback (`gtk4paintablesink`, video detection)                                                              | Yes                                                                        | `player.py:282,400-408`, `constants.py:156-158`                   |
| Telemetry                                                                                                                     | None claimed; no analytics libs observed                                   | `requirements.txt`, site privacy section                          |
| last.fm scrobbling, casting (DLNA/AirPlay), tray icon, plugins, genres, folder browse                                         | **No** (open feature requests #179, #196, #227, #28, #138, #147)           | —                                                                 |

**Confidence: high.**

---

## 3. UI/UX analysis

### 3.1 Information architecture (from code)

```
NocturneWindow (Adw.ApplicationWindow)
├─ main_stack: loading | welcome (server picker) | setup (Navidrome setup) |
│              playback (monthly recap) | content
│   └─ content: Adw.NavigationView (root pages) + Adw.BottomSheet (player footer)
│       ├─ root pages: home · albums-all · artists · songs-all · playlists · radios
│       │    (sidebar sections also expose albums-{random,starred,newest,recent,frequent},
│       │     artists-starred, songs-starred — constants.py:407-510)
│       ├─ pushed pages: AlbumPage · ArtistPage · PlaylistPage (Adw.NavigationPage)
│       └─ dialogs: SongDetailsDialog · PlaylistDialog · LyricsDialog · PageDialog(±nav view)
├─ player surfaces: footer (mini) → bottom sheet → PlayingControlPage (full) →
│   queue page · lyrics page · equalizer page (each also mirrored in the optional
│   sidebar player and in the PopoutWindow, window.py:44-50)
└─ PopoutWindow (Ctrl+P) · Adw.PreferencesDialog (Ctrl+,) · shortcuts dialog (Ctrl+?)
```

OBSERVED: `src/ui/window.blp:29-71`, `src/widgets/**` class list, `window.py:37-56,268-343`.

**Navigation model:** sidebar (`Adw.SidebarItem` with `page_tag`) → `replace_root_page` swaps the root of a single `NavigationView`; detail pages push; narrow screens (≤840 px) collapse the sidebar player into a bottom sheet via `Adw.Breakpoint` (`window.py:397-422`). Sections/items are user-hideable (`sidebar-disabled-sections/items`, `window.py:134-169`). Sidebar shows the **first 4 playlists with live covers and song counts** (`window.py:196-206`).

**Search:** per-page `Gtk.SearchBar` on Home (Ctrl+F, `home.blp:10-30`), server-side `search3` + client regex over playlist names (`navidrome.py:460-497`), plus GNOME Shell system search (`systemSearch`, top-5 per type with cover icons, `navidrome.py:499-562`).

### 3.2 Visual identity

- **Base:** stock libadwaita (Adwaita styles, `Adw.HeaderBar`, `ToolbarView`, `Clamp`); custom CSS is a thin **239-line `src/style.css`** of utility classes (`.p0/.m10`, LRC lyric list, footer padding, avatar shadow) — not a wholesale re-skin. OBSERVED `src/style.css:1-239`.
- **Signature move:** per-track **dynamic accent + background** — cover art is downsampled, `ColorThief` extracts 2 colors, and CSS is injected at runtime: `--accent-color: oklab(from rgb(...))`, blurred-cover `background-image` data-URI or a 2-stop gradient for window/sidebar/player (`player.py:661-712`). Toggles: `use-dynamic-accent`, `global/player/popout-dynamic-bg-mode` (blur|gradient) (`window.py:357-384`).
- **Extras:** home header gradient derived from the user avatar (`home.py:74-88`), optional sidebar decoration image (`window.py:386-391`), Flathub branding colors `#8bf3f5`/`#08828a` (metainfo:59-61).
- Screenshots: `/tmp/opencode/audit/nocturne/shots/` (5 site + 6 Flathub when finished).

### 3.3 Interactions

- Context menus everywhere (`CONTEXT_ALBUM/ARTIST/PLAYLIST/LYRICS…` dicts, `constants.py:512+`) with right-click **and** long-press; optional inline context button per row.
- Toasts for every queue mutation ("Playing Next/Later"), toasts for errors with "Show Details" (`main.py:158-163`).
- Multi-select mode in queues/lists with a revealed toolbar (`song/queue.py:22-44`).
- Drag & drop of audio files onto the window plays them as `EXTERNAL_SONG:` items (`window.py:393-395`, `main.py:183-199`).
- Volume uses a **cubic perceived-loudness curve** both directions (`player.py:373-390`) — a genuinely thoughtful detail.
- Lyrics view: per-word alpha lerp driven by a per-frame tick callback (`lyrics_page.py:16-68`), with optional synthetic word-timing when only plain text exists.

### 3.4 Strengths / failures

**Strengths (OBSERVED):** coherent Adwaita-native IA with a real navigation stack; breakpoint-driven responsive layout (360 px → wide); 39 declarative `accessibility { label }` blocks and 144 `tooltip-text`s in Blueprint files; 13-language i18n (de/tr/zh partially stale: de 117/335, tr 19/335, zh 1–2/335 msgids untranslated — counted from `po/*.po`); full keyboard shortcut dialog; the dynamic-accent system gives a distinct identity without fighting the platform.

**Failures (OBSERVED / issue-linked):** progress bar stuck in expanded & mini players (#318, #218); large playlists freeze the app (#103, #161); homepage left-margin bug open since #107; CJK glyphs missing in song rows (#321); blur+sidebar slows track switching (#135); `Gtk.Accessible` programmatic usage is absent (a11y is declarative only — no live-region/announce usage found); accessibility was **not** tested with a screen reader (UNKNOWN).

**Confidence: medium-high** (IA/visual claims are code-verified; "feel" judgments are inference from code + screenshots, not from running the app).

---

## 4. Subsonic/OpenSubsonic depth

### 4.1 Endpoints actually called (Navidrome backend)

All under `{url}/rest/<action>` with `v=1.16.1, c=Nocturne, f=json` (`navidrome.py:29-45`):

`ping` (170) · `getMusicFolders` (105) · `stream` (102) · `getCoverArt` (118) · `getAlbumList2` (188) · `getArtists` (208) · `getPlaylists` (237) · `getStarred` (251) · `getArtist` (256) · `getArtistInfo2` (258) · `getAlbum` (282) · `getPlaylist` (303) · `getSong` (324) · `star`/`unstar` (351-371) · `getPlayQueue` (376) · `savePlayQueue` (393) · `getSimilarSongs` (402) · `getRandomSongs` (417) · `getLyricsBySongId` (436) · `search3` (461, 501) · `getInternetRadioStations` + create/update/delete (564-604) · `createPlaylist`/`updatePlaylist`/`deletePlaylist` (606-638) · `setRating` (640) · `getTopSongs` (654) · `download` (667) · `scrobble` (690) · `getAvatar` (722) · `getSong` details (701).

**Not called:** `getOpenSubsonicExtensions`, `hifi`/`openSubsonic*` extensions, `getLyrics` (v1 legacy), `jukebox*`, `createInternetRadio`-alternatives beyond the three above. No capability probe — capability detection is _implicit_: any endpoint failure returns `{}` (`make_request`, `navidrome.py:60-73`) and the UI degrades. **Confidence: high.**

### 4.2 Auth scheme

- Classic **salted-MD5 token**: `t = md5(password + salt)`, random 8-char salt (`secret.py:46-53`), sent as `u/t/s` (`navidrome.py:35-42`).
- **Automatic apiKey fallback:** if the server answers error code **41 or 42**, the client flips `_use_apikey_auth` and retries with `apiKey=<plain password>` (`navidrome.py:64-69`) — this is the OpenSubsonic token-auth/legacy fallback path (INFERRED from behavior; the specific meaning of codes 41/42 per spec not re-verified → UNKNOWN-level detail).
- Credentials live in **libsecret**, with a plaintext-file fallback when the Secret service is unavailable (`secret.py:15-27`); one credential slot per _type_, and both Navidrome and Jellyfin store under the default `"password"` type (`login.py:145`, `jellyfin.py:338`) → INFERRED: only the currently-active integration's credential persists (consistent with the single-active-integration design).
- TLS: `verify=not trustServer` on requests (`navidrome.py:53`) and `ssl-strict` on the GStreamer `souphttpsrc` source (`player.py:392-398`) — i.e. "trust this server" disables cert verification in both paths (documented opt-in, still a risk).

### 4.3 Lyrics (provider chain)

1. **Local SQLite** `lyrics` table (`base.py:538-544`).
2. **Server:** OpenSubsonic `getLyricsBySongId` → `structuredLyrics` (synced lines converted ms→LRC timestamps) (`navidrome.py:434-453`).
3. **LRCLIB** (`https://lrclib.net/api/get`, `track_name`/`artist_name`/`album_name`, UA `Nocturne (https://jeffser.com/nocturne)`) when _Auto Download Lyrics_ is on — **provider named in code**: `base.py:488-511`; acknowledged in `SECURITY.md`.
4. Jellyfin: `Audio/{id}/Lyrics` (synced if `Start` present) (`jellyfin.py:1061-1101`); Local: embedded `USLT`/Vorbis `lyrics` tag via tinytag (`local.py:436-441`).
   Persisted results are written back to the `lyrics` table (`navidrome.py:451-453`). Open issue #346 asks for _embedded_ lyrics on the Navidrome path (currently only tag-based for Local).

### 4.4 Scrobbling & social

- Server `scrobble(submission=…)` on start/stop/change (`navidrome.py:686-694`), threshold **≥240 s or ≥ half duration** (`base.py:35-48`), 1.2 s sleep "prevent API flood protection" (`base.py:49`).
- **ListenBrainz** `POST /1/submit-listens` with token + `playing_now`/`single` listen types (`base.py:639-670`).
- Local monthly `playback_scrobble` table powers "Most Played" and the monthly recap (`base.py:626-637`, `getPlaybackScrobble` 726-738).
- **last.fm: not implemented** (open #179). Jellyfin has its own report manager incl. keep-alive `playing()` pulses (`base.py:52-58`, `player.py:587-596`).

### 4.5 Streaming URL construction & cover art

- `GET {url}/rest/stream?id=…[&maxBitRate=N]` with auth query params (`navidrome.py:96-102`). `maxBitRate` omitted entirely when set to "Original File" (0) → **no `format`/`estimateContentLength`/`contentType` params** → INFERRED: transcoding choice is left entirely to the server (Navidrome's own transcode settings decide codec/quality).
- Radio streams: HTTP GET, M3U/PLS-ish text playlists resolved by taking the first non-`#` line (`navidrome.py:80-93`).
- Downloads: `/rest/download` with `Content-Type`→extension map (`navidrome.py:661-684`); Bandcamp uses `stream?…&format=raw&maxBitRate=0` instead (`navidrome.py:1036-1044`).
- Cover art: `getCoverArt` at **240 px and 720 px**, cached in SQLite; song falls back to album cover and rewrites `coverArt` (`navidrome.py:128-156`); a signed-ish URL (auth params included) is exposed for MPRIS art (`navidrome.py:158-168`).

### 4.6 Playlists & queue portability

- Playlists are **server-owned** for Navidrome: full CRUD against `create/update/deletePlaylist`, IDs namespaced client-side with `nocplaylist-` (`navidrome.py:241,303,627,635`). Local/Bandcamp playlists are client-side JSON (`local.py:85+`, `open_json('playlists.json')`).
- **Cross-client session:** queue saved to the server on close and reloaded at launch (`window.py:83`, `navidrome.py:373-398`), plus per-playlist resume position (`savePlaylistResume`, `window.py:76-82`). Note: the resume write inside `Base.scrobble` is **unreachable** (a bare `return` precedes it, `base.py:672-689`) — only the shutdown path actually persists resume (OBSERVED; likely a regression).

**Confidence: high** for endpoints/auth/lyrics; **medium** for exact meaning of fallback error codes.

---

## 5. Audio pipeline & streaming quality

**Pipeline (OBSERVED `player.py:252,287-335`):**

```
playbin3 ──audio-filter──► equalizer-nbands(6) → rgvolume → rglimiter → spectrum
           buffer-duration 5 s, buffer-size 10 MB
           video-sink: gtk4paintablesink (optional, warns if missing)
           source-setup: souphttpsrc ssl-strict ← trustServer
```

- **Where decoding happens:** client-side, inside `playbin3`'s decodebin using the Flatpak runtime's codec plugins (INFERRED from `playbin3` + no explicit `uridecodebin` element choice; actual decoder per format UNKNOWN without running). Formats the client will _ask_ for: server default/original, or transcode limited by `maxBitRate` (§4.5). Locally readable extensions: `mp3 flac m4a oga ogg opus wav` + video `mp4 mov m4v avi webm mkv` (`constants.py:156-158`).
- **Gapless:** the mechanism is real — `about-to-finish` sets the _next_ URI without stopping (`player.py:285`, `preload_next_track` 620-625), and `stream-start` commits `songId` to the preloaded track (636-638), with `song_changed` skipping the state reset when the id matches `preloadedSongId` (746-757). That is playbin's documented gapless path. **INFERRED gapless works; not verified aurally (UNKNOWN).**
- **Crossfade:** absent (grep).
- **EQ:** 6 bands, `−12…+12 dB`, GSettings-bound per band, presets (`equalizer_page.py`, `actions.py:232-240`).
- **ReplayGain:** present and fairly complete — `rgvolume`+`rglimiter`, album mode by default, per-track `trackGain`/`albumGain` pulled from the server's `replayGain` field (`navidrome.py:332-334,704-705`) applied as `fallback-gain` with a track/album-mode switch, gated by the _Use Track and Album Gain_ preference (`player.py:772-785`). No pre-amp (#276 open).
- **Playback stability:** HTTP layer retries 3× with backoff (`base.py:165-169`), but the **GStreamer bus `message::error` handler only logs** (`player.py:344`) — no auto-skip, no reconnect, no user-visible recovery. This matches open issues _#310 "Playback stops in the middle of a song"_, _#224 "Serious performance issues and frequent freezes"_. Position/seek are polled at 64 ms; seek uses `FLUSH|KEY_UNIT` (accurate to key frame — for MP3 that's effectively sample-level, for others may snap, `footer.py:23-36`).
- **Other stability smells (OBSERVED):** `gc.collect()` runs on _every_ song change (`player.py:799`); spectrum magnitudes are extracted by **string-splitting the serialized GstStructure** in a thread (`player.py:501-513`) — fragile (the last commit audited, `36363fbe "better code for handle_spectrum"`, was touching exactly this).
- **Volume:** cubic curve mapping slider↔GStreamer volume (`player.py:373-390`).

**Confidence: high** for pipeline composition; **medium** for real-world stability claims (static reading + issue corroboration only).

---

## 6. Testing / CI / quality signals

- **Tests: none.** No `test*` files anywhere in the repo (OBSERVED `find . -name '*test*'` → empty).
- **CI: none.** `.github/` contains only `ISSUE_TEMPLATE/` (bug, feature) and `FUNDING.yml` — no workflows (OBSERVED).
- **Release process:** manual — GitHub Releases (20+ since 2026-04, latest **1.6.0 "Big Release" 2026-11-05** with an attached `.flatpak` asset), Flathub rebuilds independently (6 screenshots + 34 releases in metainfo), official AUR package; `SECURITY.md` states Flatpak is the only officially supported package. `meson.build` version `1.6.0`. Contributor note in `CONTRIBUTING.md`: **AI-generated code/PRs explicitly banned**.
- **Repo shape:** 13.6 k LOC Python + 5.2 k LOC Blueprint + 239 LOC CSS; ~2 MB repo; 71/47 py/blp files.
- **Code-health metrics (counted):** 7 `TODO`/`FIXME` (mostly MPRIS stubs), **20 bare `except:`**, 28 `except Exception`, 1 known latent `NameError`: `download_songs` references undefined `song_ids` in its partial-success branch (`src/actions.py:888`) — would raise inside the action's worker thread. Unreachable code after `return` in `Base.scrobble` (`base.py:672-689`). Class-level mutable state shared across instances (`Base.loaded_models` class attr at `base.py:144`, `CacheManager.results/events` at 77-78 — instance shadowing makes the former benign, the latter is a singleton by design).
- **Dependency surface is small and sane:** requests, colorthief, tinytag + pydbus/mpris-server/emoji/Unidecode, everything else is GNOME platform (GTK/Adw/Gst/Secret/Xdp).
- **i18n:** 13 po files, ~433 msgids; ca/es/eu/fr/it/pt_BR/ru fully translated; de 117, tr 19, zh_CN 1, zh_TW 2 untranslated (counted programmatically from `po/*.po`).

**Confidence: high** (counts are mechanical). **Overall verdict: a well-factored solo project with essentially zero automated quality gate.**

---

## 7. Community feedback themes

Snapshot: **466 ★ · 41 forks · 30 contributors (Jeffser 959 commits, next 92) · 69 open issues** (GitHub API, 2026-11-28). Keyword classification (mine): **34 stability/crash/perf · 21 feature · 8 other · 2 i18n · 2 packaging · 2 UX.**

Recurring themes:

1. **Crashes & freezes around queue/page mutation** — #275 (crash removing a song mid-queue), #274 (removed song still plays), #264 (Favorites crash), #247 (artists page crash), #291/#30 (crash on start), #161/#103 (large playlists freeze), #224 (performance/freezes), #92 (RAM growth), #345/#328 (pages failing to initialize). This is the dominant cluster and the app's biggest liability.
2. **Playback correctness** — #310 playback stops mid-song, #318/#218 progress bar not advancing (expanded/mini player), #221 rewind speeds up playback after idle, #199 not responding to media-key skips, #292 random queue stuck on first track's metadata.
3. **Feature requests** — embedded lyrics (#346), last.fm (#179), casting (#196), tray (#227), genres (#138), folder browsing (#147), reverse-proxy/basic-auth (#146), ReplayGain pre-amp (#276), codec/loudness display (#272), audiobooks (#342), plugins (#28), Android (#141)/Windows (#112).
4. **Server-ecosystem quirks** — #244 known Bandcamp issues, #209/#200 empty/missing albums with Jellyfin, #309 Jellyfin quick-connect, #127 Funkwhale, #146 auth proxies.
5. **Polish & i18n** — #321 CJK glyphs, #107 homepage margin, #31 system icons, #265 Italian, #50 Polish, #15/#18 Snap/AppImage packaging.

Positive signals: fast release cadence (34 metainfo releases), responsive-looking issue templates, growing contributor base, official Flathub + AUR presence.

**Confidence: medium-high** (keyword grouping is my own; individual issue titles are verbatim from the API).

---

## 8. Top 5 ideas worth stealing — and what Nocturne gets wrong

### Worth stealing

1. **Managed-server mode** — the client can _bootstrap and run its own Navidrome_ (`ND_MUSICFOLDER` subprocess, start/stop status row in login, `navidrome.py:737-803`). Zero-setup "I just want my music organized" onboarding no other Subsonic client offers.
2. **Monthly "Playback" recap** — a local play-count table feeds an auto-generated top-songs queue and a celebratory page with a once-a-month prompt (`base.py:626-638`, `window.py:239-262`, `actions.py:173-193`). Spotify-Wrapped energy, ~100 lines, fully offline, feeds retention without telemetry.
3. **Cover-art-derived dynamic theming** — ColorThief → `oklab(from rgb(...))` accent + blurred-cover/gradient backgrounds injected as CSS, with per-surface toggles (`player.py:661-712`). Cheap, distinctive, respects Adwaita (it overrides `--accent-color` rather than restyling widgets).
4. **Lyrics cascade + karaoke-grade rendering** — DB → OpenSubsonic `getLyricsBySongId` → LRCLIB, all persisted back to SQLite; synced lines rendered with per-word alpha lerping and synthetic word-timing for plain text (`base.py:478-544`, `navidrome.py:424-458`, `lyrics_page.py:16-68`).
5. **Queue/session portability + autoplay** — `getPlayQueue`/`savePlayQueue` on close/launch gives cross-client session handoff for free, and autoplay = `getSimilarSongs(dominant artist)` with `getRandomSongs` fallback (`navidrome.py:373-398`, `actions.py:195-230`). Also worth copying: GNOME Shell search provider + D-Bus/CLI remote control (`main.py:45-64,238-275`).

### What Nocturne gets wrong

1. **The "keeps cache information of most elements" claim doesn't hold across restarts** — only images/lyrics/scrobbles persist; library metadata is refetched every launch → "app always starts empty" (#93) and RAM growth (#92, `loaded_models` never evicted).
2. **No playback-level error recovery** — GStreamer errors are logged and forgotten (`player.py:344`); HTTP retries don't help a stalled pipeline (#310). No network monitoring either.
3. **Zero tests/CI with a crash-heavy issue backlog** — 34 of 69 open issues are stability; known `NameError` (`actions.py:888`) and unreachable resume code (`base.py:672`) ship untouched.
4. **Fragile hot paths** — spectrum parsed via string-splitting serialized GstStructures, `gc.collect()` per track, thread-per-action with no exception boundary, class-level shared caches.
5. **Capability/UX gaps for a "Subsonic client"** — no OpenSubsonic extension probe (silent `{}` failures), MPRIS shuffle/playlists stubbed, no last.fm, no crossfade, plaintext password fallback file, and `trustServer` silently disables TLS verification in both HTTP and GStreamer paths.

---

## 9. Evidence appendix

**Repo:** clone at `/tmp/opencode/audit/nocturne/repo` (depth 1, `36363fbe`, 2026-11-16). Key files read in full: `src/integrations/base.py` (749), `src/integrations/navidrome.py` (1061), `src/widgets/playing/player.py` (800), `src/window.py` (422), `src/main.py` (279); partially: `local.py`, `jellyfin.py`, `actions.py`, `preferences.py`, `constants.py`, `models.py`, `sql_instance.py`, `secret.py`, `lyrics_page.py`, `queue.py`, `home.py`, `welcome.py`, `login.py`, `spectrum.py`, `footer.py`, `equalizer_page.py`, `popout_window.py`, `download_row.py`, `discord_rpc.py`; all `src/ui/*.blp` (47) skimmed for structure; `meson.build`, `com.jeffser.Nocturne.yml`, `python3-requirements.yaml`, `requirements.txt`, `data/*.metainfo.xml.in`, `gschema.xml`, `SECURITY.md`, `CONTRIBUTING.md`, `README.md`.

**APIs used:**

- `https://api.github.com/repos/Jeffser/Nocturne` (stars/forks/issues/language/license/pushed_at)
- `https://api.github.com/repos/Jeffser/Nocturne/releases?per_page=20` (release list)
- `https://api.github.com/repos/Jeffser/Nocturne/issues?state=open&per_page=100` (69 open issues)
- `https://api.github.com/repos/Jeffser/Nocturne/contributors?per_page=100` (30 contributors)
- `https://flathub.org/api/v2/appstream/com.jeffser.Nocturne` (metadata, 6 screenshots, releases)
- `https://jeffser.com/nocturne/` (marketing claims, screenie1-5)

**Screenshots saved for reviewers** (`/tmp/opencode/audit/nocturne/shots/`):

- `site-screenie1.png` … `site-screenie5.png` (1050×750, from the official site)
- `site-logo.svg`
- Flathub appstream screenshots (all 6 downloaded): `flathub-shot1.png` (Main homepage), `flathub-shot2.png` (Song queue), `flathub-shot3.png` (Lyrics), `flathub-shot4.png` (Song list), `flathub-shot5.png` (Album page), `flathub-shot6.png` (Mini Player)

**Not done (scope honesty):** app not built/run; no performance, latency or audio-quality measurements; no screen-reader/keyboard a11y test; no audit of the Jellyfin backend beyond lyrics/reporting call sites; `getOpenSubsonicExtensions`-level protocol negotiation not exercised against a live server.

---

## Verdict (vs Resonance)

**Best at:** managed-Navidrome bootstrap onboarding; cover-art dynamic theming; lyrics cascade + karaoke rendering; queue/session portability (`getPlayQueue`/`savePlayQueue`); GNOME-native polish (search provider, D-Bus CLI); monthly offline playback recap.

**Weak vs Resonance:** zero tests and zero CI under a crash-heavy backlog (34/69 open issues are stability); no persistent library cache across restarts; no playback error recovery; no crossfade; plaintext-password fallback and `trustServer` TLS bypass; no written design canon (stock Adwaita + a 239-line CSS utility layer).

**Top ideas worth adopting (detail in Deliverable 9):**

1. Cover-art-derived dynamic accent/theming (Resonance's theme is static tokens).
2. Lyrics cascade with write-back + per-word karaoke rendering.
3. Monthly offline "Playback" recap (stats Resonance has raw data for but never presents).
4. Queue save/restore on close/launch for cross-client session handoff (Resonance has an outbox for mutations but no play-queue sync).
5. Managed-server idea only if onboarding non-technical users becomes a goal (P3).

**Not checked (scope honesty):** app never built or run; no performance, latency or audio-quality measurements; no screen-reader/keyboard a11y test; Jellyfin backend only spot-checked; no live-server protocol negotiation test.
