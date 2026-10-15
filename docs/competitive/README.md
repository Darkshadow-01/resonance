# Competitive matrix — Resonance vs the Navidrome/OpenSubsonic client field

Purpose: make the 60-day claim ("better versions of NaviBeat and AmpSonic")
**falsifiable**. This document scores Resonance against every client in the
Navidrome apps directory that competes for the platforms we ship.

Method note (Andrej discipline): **criteria first, then scores, then evidence.**
A row is only scored when we have a source for the competitor's claim (directory
entry, product page, README) — never from memory. Rows we have not yet scored say
`unscored`, not a guess.

Source inventory: the Navidrome apps directory lists **102 apps**
(https://www.navidrome.org/apps/). The full alphabetical list is in the appendix.
One-line competitor claims below are quoted from that directory unless a product
page is named.

## 1. Scope

- **Arena** (scored): apps that ship **Android** or **Linux desktop/terminal** —
  the platforms our 60-day plan targets.
- **Context** (listed, not scored): Apple-only, web-only, tvOS-only and
  plugin/companion apps. They do not compete for our platforms.

## 2. Criteria (the axes we compete on)

| #   | Axis                         | What "win" means                                                           | Provisional Resonance position                                          |
| --- | ---------------------------- | -------------------------------------------------------------------------- | ----------------------------------------------------------------------- |
| A1  | Platforms shipped            | Breadth across Android AND Linux (deb/rpm/AppImage) from one codebase      | Android + Linux — from one codebase (differentiator)                    |
| A2  | Playback depth               | Gapless, crossfade, EQ, ReplayGain, bit-perfect, format support            | **After ADR-001**: native Rust core → parity target, not today          |
| A3  | Library scale & speed        | Local index, search latency on 10k–100k tracks, memory                     | Local SQLite + FTS; needs measured baselines (eval harness)             |
| A4  | Offline & sync               | Downloads, LRU cache, prefer-downloaded, durable mutation outbox           | Strong already (`server_id` scoping, offline outbox)                    |
| A5  | Lyrics                       | Synced (LRC) + karaoke, server + lrclib providers                          | Partial (server lyrics); synced/karaoke = Track B                       |
| A6  | Output targets / casting     | UPnP/DLNA, AirPlay, Chromecast, Sonos, jukebox mode, USB DAC / bit-perfect | Missing → Track B (casting)                                             |
| A7  | Customisation                | Pin/hide Home rows, configurable player buttons, accent colour, themes     | Partial; accent system + Home pinning = Track B                         |
| A8  | Discovery                    | Mixes, instant mix, listening stats, smart playlists                       | Missing → Track B (stats from own history)                              |
| A9  | Server compatibility         | Subsonic / OpenSubsonic / Navidrome / multi-library / multi-server         | Subsonic + OpenSubsonic + multi-server + multi-library                  |
| A10 | Privacy                      | No analytics, no accounts, no backend, scrobbles via the server            | **Win by canon** — zero analytics; F-Droid-compatible                   |
| A11 | Free software & distribution | Source available, F-Droid, distro repos                                    | MIT; F-Droid + deb/rpm/AppImage (Track C)                               |
| A12 | Accessibility & i18n         | Documented a11y, languages                                                 | Audited a11y + contrast ratchets; 2–3 languages                         |
| A13 | Design rigour                | Measurable, documented, enforced design system                             | **Win by canon** — `DESIGN.md` + enforcement tests; unique in the field |
| A14 | Platform integration         | MPRIS/SMTC, media keys, widgets, Android Auto/CarPlay, share intents       | MPRIS done; Android media session + widget = Track C                    |

Scoring legend: **W** = we expect to win · **P** = parity · **L** = we lose today ·
`—` = competitor does not ship the axis · `?` = unscored / needs a source.

## 3. Arena — Android

| App                    | Platforms                             | Licence     | Directory claim (verbatim sense)                                                                                                                             | Leads on            |
| ---------------------- | ------------------------------------- | ----------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------- |
| Symfonium              | Android                               | Free trial  | 256-band EQ, AutoEQ, gapless, Android Auto, Wear OS, aggregation of many sources                                                                             | A2 (EQ depth)       |
| Firmium                | Linux, Windows, Android               | —           | Gapless, crossfade, offline, 18+ themes, synced lyrics, 10-band EQ, podcasts, smart radio, Android Auto, Wear OS                                             | A1, A2, A7          |
| Resonus                | Android, iOS                          | —           | Synced lyrics w/ tap-to-seek, offline, gapless, crossfade, EQ, ReplayGain, UPnP/DLNA + Sonos casting, Android Auto, queue sync, hide/reorder almost anything | A2, A6, A7          |
| Vibrdrome              | Android, iOS, web                     | —           | Gapless, 10-band EQ, visualizers, synced lyrics, CarPlay/Android Auto, offline, multi-server                                                                 | A2, A6              |
| Vici                   | Android, Windows, Linux               | Open source | MilkDrop visualizer, synced lyrics, on-device Last.fm, endless random mix, **home-screen widget**, desktop queue sidebar + media keys, `vici-tui`            | A1, A14 (widget)    |
| DSub2000               | Android                               | Open source | Drag-drop playlists, gapless, lockscreen, customisable cache/network                                                                                         | A4                  |
| DSub                   | Android                               | Open source | Auto full-song caching, gapless, jukebox, Bluetooth controls, infinite shuffle                                                                               | A4, A6 (jukebox)    |
| Ultrasonic             | Android                               | Open source | Offline mode, multi-server, Material You, bookmarks, jukebox                                                                                                 | A9                  |
| Tempus (fork of Tempo) | Android                               | Open source | Gapless, Android Auto, Chromecast, podcast/radio, **multi-library**                                                                                          | A6, A9              |
| NaviPlayer             | Android                               | Open source | Material 3 + Media3                                                                                                                                          | A7 (platform look)  |
| Musly                  | Android                               | Open source | Apple-Music-inspired, offline, playlists, Android Auto                                                                                                       | A7                  |
| Solound                | Android                               | Free        | Hi-Res: FLAC/DSD/ALAC/WAV, synced lyrics, ReplayGain, crossfade, EQ, stats                                                                                   | A2 (format breadth) |
| Meringo                | Android                               | Free trial  | **Bit-perfect USB DAC** with hash-verified receipts                                                                                                          | A2 (bit-perfect)    |
| Subwave                | Android                               | Paid        | MilkDrop (ProjectM) visualizers, EQ, synced lyrics, offline cache, dashboard                                                                                 | A2 (visuals)        |
| CapAudio               | Android (+local)                      | IAP         | Local + Subsonic + podcasts, music alarms, on-device AI playlists, widgets, lyric translation                                                                | A8                  |
| Norrklang              | Android Automotive OS                 | Open source | Native in-car app, generated mixes, voice search, per-network quality                                                                                        | A6 (car)            |
| NostalgicPod           | Android, iOS                          | Paid        | iPod click-wheel UI, hi-res local + Navidrome, retro games                                                                                                   | A7 (novelty)        |
| Amcfy Music            | Android, iOS                          | Free        | Smart offline caching, EQ, playback speed, lyrics, crossfade, multi-server                                                                                   | A4                  |
| Chora                  | Android                               | Open source | Material 3, offline, synced lyrics, transcoding, Android Auto                                                                                                | A4                  |
| Castafiore             | Android, web                          | Open source | Customisable home, offline, favourites, playlists, radio, lyrics, ListenBrainz                                                                               | A7                  |
| Subtracks              | Android                               | Open source | Gapless, multi-server, filterable views, scrobbling                                                                                                          | A9                  |
| Record Collection      | Android                               | Open source | Album-first, offline                                                                                                                                         | A7                  |
| project blue           | Android, Android TV                   | Open source | Caching, device sync, local playback, Android TV                                                                                                             | A1                  |
| Solomorph              | Android                               | IAP         | No brand colour — colour sampled from playing art; per-device EQ; merged multi-server                                                                        | A7, A13             |
| JellyBox               | Android, iOS, macOS                   | Open source | CarPlay + Android Auto, offline, Continuity, daily mixes, casting, artwork theming                                                                           | A6, A8              |
| SonaWave               | Android, Win, macOS, Linux, HarmonyOS | IAP         | Synced lyrics, EQ, offline, 3 languages                                                                                                                      | A1                  |
| Sylvakru               | Android, iOS, Win, macOS, Linux       | IAP         | Local + self-hosted; free on non-iOS                                                                                                                         | A1                  |
| Substreamer            | Android, iOS                          | Open source | Offline, ratings, scrobbling, analytics, playback speed                                                                                                      | A4                  |
| EchoSpace              | Android, iOS                          | IAP         | Audiophile positioning, minimalist, wide decoding                                                                                                            | A2                  |
| Gelly                  | Linux, mobile                         | Open source | Native, lightweight, Rust                                                                                                                                    | A1                  |

## 4. Arena — Linux desktop / terminal

| App                    | Platforms              | Licence            | Directory claim (verbatim sense)                                                                                                                                                    | Leads on       |
| ---------------------- | ---------------------- | ------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------- |
| **NaviBeat for Linux** | Linux                  | Free (proprietary) | Lyrics + karaoke, offline, radio, 10-band EQ + ReplayGain + crossfade, AutoMix, Last.fm + ListenBrainz, UPnP/DLNA, `--tui`, Rockbox sync; apt/dnf/pacman + AppImage, x86_64 + arm64 | A1, A2, A5, A6 |
| Supersonic             | Linux, Win, macOS      | Open source        | MPV gapless, waveform seekbar, 15-band EQ, ReplayGain, MPRIS/SMTC, DLNA casting, lyrics, library management                                                                         | A2, A6         |
| Feishin                | Web, Linux, Win, macOS | Open source        | MPV **and** web backends, **smart playlist editor for Navidrome**, synced lyrics, scrobbling                                                                                        | A2, A8         |
| Nokkvi                 | Linux                  | Open source        | Own **PipeWire** engine, gapless, opt-in **bit-perfect**, GPU visualizer, in-app smart playlists, **shell control of the running player**                                           | A2, A14        |
| Pawse                  | Linux, Win, macOS      | Open source        | One library = local files + Subsonic, **exclusive (bit-perfect) output**, gapless, synced lyrics, customisable scrobbling                                                           | A2, A9         |
| Sonora                 | Linux (GPUI)           | Open source        | Gapless, EQ, synced **and karaoke** lyrics, scrobbling, themes + icon packs, local files beside server library                                                                      | A2, A5, A7     |
| Aura                   | Linux, Win, macOS      | Open source        | Rust audio engine, instant full-text search, OS media controls, tiny memory                                                                                                         | A2, A3         |
| Psysonic               | Desktop                | Open source        | "Modern, gorgeous, blazing fast"                                                                                                                                                    | A3             |
| Nocturne               | Linux (GNOME)          | Open source        | GNOME-native, visualizers, auto lyrics fetch, MPRIS                                                                                                                                 | A14            |
| Aonsoku                | Desktop (Electron)     | Open source        | Podcasts, LRCLIB lyrics, radio, scrobbling                                                                                                                                          | A5             |
| Tributary              | Linux (GTK4)           | Open source        | Rhythmbox-style manager, pure Rust + libadwaita                                                                                                                                     | A7             |
| Ferrosonic             | Linux (TUI)            | Open source        | Bit-perfect PipeWire sample-rate switching, gapless, MPRIS2, cava visualizer                                                                                                        | A2             |
| Ratune                 | TUI                    | Open source        | Gapless, album art in terminal, visualizer, synced lyrics, fzf search, MPRIS                                                                                                        | A2             |
| SubTUI / Termsonic     | TUI                    | Open source        | Light terminal playback, browsing, starring, scrobbling                                                                                                                             | —              |
| Strawberry             | Linux, Win, macOS      | Open source        | Audiophile bit-perfect, wide format support, playlist management                                                                                                                    | A2             |
| EKO                    | macOS only             | Open source        | Bit-perfect, **honest SOURCE → OUTPUT signal-path display**, 10-band EQ, ReplayGain, FFT spectrum, neumorphic UI                                                                    | A2, A13        |

Context (not scored): AmpSonic, NaviBeat (Apple), Amperfy, Minidisc, Narjo,
Cassette, Shelv, Primuse, Dromify, Arpeggi, Cadence, play:Sub, iSub, Kolis-Music,
Lyris, melia, SubSwift, Sound Room, SoundFlow, Spindle, TunaBand, SonicMate,
NetMusic, Sonora (iOS), PixelAmp, Wavelength, Darktone, Dromify, RoadSonic,
Nautiline, SubSonify, NostalgicPod(iOS); web-only: Airdrome, Airsonic Refix,
ampcast, Mist, tinysub, Thunderdrome, Aurial, Subplayer, Subfire; plugins/
companions: bonob, Intro Quiz, naviList, Raycast Extension, Kodi plugin,
upmpdcli plugin, SUB/WAVE Radio, SubMusic (Garmin).

## 5. Where Resonance stands (summary, honest)

- **We win today:** A10 (privacy — zero analytics, F-Droid-compatible), A11
  (MIT + F-Droid + distro packaging), A13 (documented, enforced design system —
  unique in the field), A9 (multi-server + multi-library already shipped).
- **We reach parity in Track B:** A2 (native Rust audio core: gapless, crossfade,
  EQ, ReplayGain), A3 (measured baselines), A5 (synced lyrics), A6 (casting),
  A7 (Home pinning + accent system), A8 (stats from own history).
- **We lose / partially lose today:** A2 vs Symfonium's 256-band EQ and Meringo's
  bit-perfect USB DAC; A6 vs apps shipping casting already; A12 language count
  (2–3 vs NaviBeat's 12) — accepted cut.
- **Structural differentiator:** **one Tauri codebase, desktop + Android, one
  native audio core.** No competitor in the arena ships Android _and_ three Linux
  distribution families _and_ a terminal path from a single codebase.

## 6. Maintenance

Filled axis-by-axis as slices land. Each Track B/C slice that moves an axis
updates its row **and** adds the evidence (test, probe, or measured baseline)
that justifies the score. A score without a source is a bug in this document.

## Appendix — all 102 directory apps

Airdrome · Airsonic Refix · Amcfy Music · ampcast · Amperfy · AmpSonic · Aonsoku ·
Arpeggi · Aura · Aurial · bonob · Cadence · CapAudio · Cassette · Castafiore ·
Chora · Darktone · Dromify · DSub · DSub2000 · EchoSpace · EKO · Feishin ·
Ferrosonic · Firmium · flo · foo_opensubsonic · Gelly · Intro Quiz · iSub ·
JellyBox · Kolis-Music · Lyris · melia · Meringo · Minidisc · Mist · Musiver ·
Musly · Narjo · Nautiline · NaviBeat · NaviBeat for Linux · Navic · naviList ·
NaviPlayer · NetMusic · Nocturne · Nokkvi · Norrklang · NostalgicPod · Pawse ·
PixelAmp · play:Sub · plugin.kodi.navidrome · Primuse · project blue · Psysonic ·
Ratune · Raycast Extension · Record Collection · Resonus · RoadSonic · Shelv ·
Solomorph · Solound · SonaWave · SonicMate · Sonora · Sonora · Sound Room ·
SoundFlow · Spindle · Strawberry · SUB/WAVE Radio · Subfire · Submariner ·
SubMusic · Subplayer · Subsonic Plugin for upmpdcli · SubSonify · Substreamer ·
SubSwift · Subtracks · SubTUI · Subwave · Supersonic · Sylvakru · Symfonium ·
Tempo · Tempus · Termsonic · Thunderdrome · tinysub · Tributary · TuneBand ·
Ultrasonic · Vibrdrome · Vici · Wavelength · Wavio · Yuzic
