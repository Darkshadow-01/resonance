# Reference recon: AmpSonic (Mac, iPhone, CarPlay)

Clean-room: features and architecture observed from public sources. Described in
our own words. **No assets, copy, code or identifiers may ship.** Captures stay
gitignored under `replica/screens/`.

Date: 2026-10-15 · Reconned for: the 60-day "better versions" pass (Track A).

## Sources

| #   | source                   | URL                                        | notes                                                     |
| --- | ------------------------ | ------------------------------------------ | --------------------------------------------------------- |
| 1   | Product home             | https://ampsonic.reserveapps.com/          | positioning; "Free", macOS 14+ / iOS 17+                  |
| 2   | Mac page                 | https://ampsonic.reserveapps.com/mac       | library, playback, Home/player customisation, offline     |
| 3   | Audio page               | https://ampsonic.reserveapps.com/audio     | gapless / crossfade / ReplayGain / EQ / quality in detail |
| 4   | Navidrome setup guide    | https://ampsonic.reserveapps.com/navidrome | connection model, local address, proxy, cert trust        |
| 5   | Navidrome apps directory | https://www.navidrome.org/apps/            | licence + one-line positioning                            |

## What it is

A **free**, proprietary, native Swift app for Mac, iPhone and CarPlay (v1.18.0 at
time of writing, by Jeppe Andersen). One codebase, Apple platforms only. Talks to
Navidrome / Subsonic / OpenSubsonic / Ampache. No ads, no accounts, no tracking.

**Core feel:** the **speed** client. Its pitch is not feature count — it is
"opens fast, scrolls large libraries smoothly, stays out of your way". Every page
leads with performance, then a small, precise set of audio and customisation
features.

## What it leads on

### 1. Performance as the product

- Native Swift, "real Mac app", **local index of the library** kept on device so
  **search answers as you type** and long album/song lists scroll without waiting
  for the server. Explicitly stated for "tens of thousands of songs".
- Low CPU is a stated goal. This is the bar we must match on Linux/Android with a
  webview stack — it is the single strongest argument for the native audio core
  and for treating scroll/search latency as a **measured** eval, not a feeling.

### 2. Configurable Home and player

- **Pin** albums, artists and playlists to Home; **hide** the rows you skip; **add
  a Home row from any playlist or smart playlist**.
- **Choose the buttons in the player**: e.g. skip buttons of 10 / 15 / 30 seconds,
  hide what you never use. Same settings surface on Mac, iPhone and CarPlay.
- Changeable keyboard shortcuts.

### 3. Audio path (detailed, all on-device)

- **Gapless**: loads the next song before the current one ends.
- **Crossfade 1–12 s, equal-power**; a **"Keep Albums Gapless"** switch stops the
  crossfade between songs that follow each other on an album; **skipped songs and
  radio never crossfade**.
- **Playback speed 0.5×–2× without pitch change.**
- **ReplayGain**: Track or Album mode (Album falls back to the track value),
  **preamp ±12 dB**, **"Prevent Clipping" on by default** using each song's peak.
  Values are read **from the server** — nothing is scanned on the device.
- **10-band EQ** (31 Hz–16 kHz, ±12 dB per band) with presets and a
  **draggable curve**; user presets saved by name.
- **Quality**: set separately for Wi-Fi, cellular and downloads. Original plays
  FLAC / ALAC / WAV / AIFF untouched; a limit from 320 down to 96 kbps asks the
  **server** to convert to MP3. An **Audio Format badge** shows what is actually
  playing (e.g. "FLAC · 1,024 kbps") including when the server converted.

### 4. Library & queue

- Search everything with **⌘K**; browse by album, artist, genre, **decade**, or
  **folder**; sort by title/artist/year/date added.
- Favourites and ratings **sync with the server, even offline** (we already do this
  via the durable outbox).
- Right-click a song → **Go to Album / Go to Artist / Preview** (preview without
  touching the queue).
- **Instant Mix** from any song, album or artist; **sleep timer**; edit the queue
  while it plays.

### 5. Offline model

- Download albums and playlists; **recently-played cache** so a slow server does
  not stop the music; a **cache size limit**; **multiple servers, each with its
  own library** (we already scope every row by `server_id`).

### 6. Connection model worth copying

- Navidrome = choose **Subsonic** as the type (no separate Navidrome option).
- Optional **local/home network address** used when on the home network, with a
  documented **Local Network permission** requirement and a **fallback to the
  server address** when the local one does not answer.
- **Token auth** (salted hash) only — and it states plainly that servers accepting
  only plain passwords or API keys (e.g. some LDAP users) cannot be used.
- **Reverse-proxy headers** for identity-aware proxies; **self-signed certificate**
  showing the cert and letting the user trust it (local/Tailscale only on Mac).

### 7. Honest limits (a pattern, not a feature)

- The audio page documents exactly what happens **over AirPlay**: EQ, ReplayGain
  and crossfade **do not apply**, and transitions **may not be gapless**, because
  the DSP runs on-device. It documents where the promise stops instead of
  overstating it.

## What we take / skip / where we beat

**Take (as patterns):** "speed is the product" → we add **measured baselines**
(launch, 50k-track scroll, search latency, memory) as a first-class eval; pin/hide
Home rows and configurable player buttons; the crossfade rules (**gapless albums,
no crossfade on skips/radio**) — those are the exact rules we will implement in the
audio core; the ReplayGain option set (track/album, preamp, clip prevention);
server-side quality ladder with an honest codec badge; the local-address-with-
fallback connection model; the **document-the-limit** habit (pairs with NaviBeat's).

**Skip:** CarPlay equivalents, ⌘K/macOS keyboard idioms as-is (we map to our own
palette which already exists), Ampache API (out of scope — we speak Subsonic /
OpenSubsonic).

**Where we beat it:** AmpSonic is Apple-only, closed, and has **no desktop Linux,
no Android, no casting, no terminal client, no multi-library view, no casting**.
Its strengths — speed and configurability — are exactly what a single Tauri
codebase with a native Rust audio core can match, while we additionally ship
Android + three Linux distributions, casting, and the audited design gates.
