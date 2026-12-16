# extracted — AmpSonic (Mac, iPhone, CarPlay)

## 1. Identity

A free, proprietary, native Swift Navidrome/Subsonic/OpenSubsonic/Ampache client for Apple
platforms only (by Jeppe Andersen; v1.18.0 at time of writing). No ads, no accounts, no tracking.
In the set as the **speed** reference — "opens fast, scrolls large libraries smoothly, stays out
of your way" — and because its **audio page** is the most precisely written specification of an
audio path any client in the directory publishes.

Feature-level recon (in our own words): `replica/ampsonic.md`.

## 2. Coverage

Observed, not censused: product home, Mac page, **audio page (in detail)**, the Navidrome setup
guide, and the directory listing. The audio page is unusually explicit, so most claims below are
the reference describing its own behaviour rather than us inferring it.

## 3. Palette

Dark-first, Apple-platform native, one codebase. No palette values borrowed; Resonance's surfaces
stay warm charcoal per set A's measurements and `DESIGN.md` §2.

## 4. Typography

Platform type, not a portable specimen. The transferable rule is a **density** one: large lists
are built to be scrolled and scanned, with per-row actions revealed on hover/right-click rather
than permanently occupying the row. That is the same posture as set A's decision 5/14 rows.

## 5. Shape

Not measured. Structurally notable: the **customisation surface is the same on Mac, iPhone and
CarPlay** — one settings model, three shells. For us that is the argument for putting these
preferences in one place (Settings → Playback/Appearance) rather than per-platform.

## 6. Layout

- Browse by album, artist, genre, **decade**, **folder**; sort by title/artist/year/date added.
- **⌘K** search over everything; **as-you-type** answers from a **local index** of the library,
  explicitly for "tens of thousands of songs".
- **Pin** albums/artists/playlists to Home; **hide** rows you skip; **add a Home row from any
  playlist or smart playlist**.
- **Choose the player's buttons** — e.g. skip 10/15/30 s — and hide the ones you never use.
- **Instant Mix** from any song/album/artist; sleep timer; edit the queue while it plays.
- Right-click a song → **Go to Album / Go to Artist / Preview** (preview without touching the
  queue) — the "inspect without committing" idiom.

## 7. Components observed

- **Audio page as a spec** — the reference for our own audio settings surface:
  - **Gapless**: load the next song before the current one ends.
  - **Crossfade 1–12 s, equal-power**, plus a **"Keep Albums Gapless"** switch that stops the
    crossfade between songs that follow each other on an album; **skipped songs and radio never
    crossfade**. These are the exact rules `src-tauri/src/audio/dsp.rs` implements.
  - **Playback speed 0.5×–2× without pitch change.**
  - **ReplayGain**: Track or Album mode (Album falls back to the track value), **preamp ±12 dB**,
    **"Prevent Clipping" on by default** using each song's peak — values **read from the server**,
    nothing scanned on device.
  - **10-band EQ**, 31 Hz–16 kHz, ±12 dB per band, with presets and a **draggable curve**, and
    user presets saved by name.
  - **Quality** set separately for Wi-Fi, cellular and downloads; "original" plays losslessly
    untouched, a limit from 320 down to 96 kbps asks the **server** to convert; an **Audio Format
    badge** names what is actually playing (e.g. "FLAC · 1,024 kbps") including when the server
    converted.
- **Connection model** — Navidrome = choose Subsonic (no separate type); an optional
  **home-network address with automatic fallback** to the server address; **token auth only**, and
  it states plainly that plain-password/API-key servers (some LDAP users) cannot be used;
  reverse-proxy headers; a self-signed certificate flow that shows the cert and lets the user
  trust it.
- **Offline** — download albums/playlists; a recently-played cache so a slow server does not stop
  the music; a **cache size limit**; **multiple servers, each with its own library**.
- **Favourites and ratings sync with the server, even offline** (we do this via the durable outbox).

## 8. Motion

Not a motion reference. Nothing borrowed; the motion vocabulary in this set comes from MD Vinyl
(Android).

## 9. Accessibility signals

No published audit; Apple-platform apps inherit platform a11y (Dynamic Type, VoiceOver) that a
webview app must implement explicitly. Treat as **not evidence** for our bar.

## 10. Borrow for Resonance

**Take:**

- **"Speed is the product" → measured, not felt.** The claim becomes a metric: our eval harness
  (`npm run eval`, slice 17) measures launch, a 50k-track albums/artists page, FTS search and store
  size against a committed baseline. This is the single most transferable idea in the set.
- **The audio settings surface**, item for item: gapless, crossfade 1–12 s equal-power, the
  album exception, no crossfade on skips/radio, ReplayGain track/album + preamp + clip prevention,
  10-band EQ with a curve and named presets, a per-network quality ladder, and an honest codec
  badge. → the audio core (ADR-0005 / slices 19a–19f) and `DESIGN.md` §9.
- **Pin/hide Home rows, configurable player buttons, changeable shortcuts**, with **opinionated
  defaults that ship** — configuration must not become a settings wall. → `DESIGN.md` §9
  (configurable surfaces).
- **Local index + as-you-type search** as a commitment, not a feature bullet — we already keep a
  local SQLite mirror with FTS5; the commitment is that search never waits on the network.
- **The "document the limit" habit**, which pairs with NaviBeat's: the audio page states exactly
  what happens over AirPlay (EQ, ReplayGain and crossfade do not apply; transitions may not be
  gapless, because the DSP runs on-device). → `DESIGN.md` §9 (copy honesty) and the reference for
  how we should write our own platform caveats.
- **Local address with fallback**, and a cert-trust flow that shows the certificate — a
  connection-model pattern we should match where the platform allows.

**Skip:** CarPlay equivalents, Ampache API (we speak Subsonic/OpenSubsonic), macOS keyboard idioms
as-is (we map to our own command palette, which already exists).

## 11. Evidence pointers

`replica/ampsonic.md` (sources table: ampsonic.reserveapps.com/ · /mac · **/audio** · /navidrome ·
navidrome.org/apps). Audio-path rules and the quality ladder are the reference's own published
descriptions. No captures committed.
