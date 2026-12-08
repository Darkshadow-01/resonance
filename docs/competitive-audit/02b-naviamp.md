# Deliverable 3b — GoosePod / Naviamp: product & technical teardown

> Evidence base: source cloned 2026-11-28 (`goosepod/naviamp`, shallow) plus the
> project's own maintained docs (`docs/`), official site https://goosepod.com/naviamp/,
> GitHub API issue sample (91 open issues). Tags: **OBSERVED** (file:line),
> **INFERRED**, **UNKNOWN**. App not run; no performance measured by us.

## 1. Product snapshot

|                 |                                                                                                                                                                            |
| --------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Positioning     | "Your music, wherever it lives" — one player for Aurral, Navidrome, Subsonic/OpenSubsonic, Jellyfin, Bandcamp                                                              |
| Licence / stars | GPL-3.0 (with a BASS linking exception, `BASS-LINKING-EXCEPTION.md`), 26★ — **small stars, large output** (v2.11.3, store releases)                                        |
| Platforms       | Windows (MS Store), macOS (Mac App Store), Linux (signed Flatpak w/ bundled Java, DEB/RPM/ZIP), Android (APK + closed Play alpha), iOS (TestFlight beta), Android TV, tvOS |
| Business        | Free; no ads; "no third-party tracking SDKs" (site — dependency-level claim not independently grepped in full: **INFERRED** consistent with `THIRD_PARTY_NOTICES.md`)      |

**Philosophy:** capability-honest multi-provider client — "hides or gracefully
falls back from server-specific features instead of leaving broken controls
behind" (site), backed by code (`NavidromeConnection.kt`, provider profiles).

## 2. Architecture

**Stack (OBSERVED):** Kotlin Multiplatform + Compose Multiplatform, Gradle
multi-module (`settings.gradle.kts`):

- `core/` — `domain`, `host-api`, `app`, `bootstrap`, `presentation`, `storage`
  (**SQLDelight** over SQLite, `core/storage/build.gradle.kts:7-44`), `ui`
  (162 common UI files), `testkit`, `tls-testkit` (mutual-TLS fixtures).
- `providers/` — `navidrome` (67 files), `jellyfin`. Bandcamp/Aurral are
  provider profiles inside the navidrome provider (site).
- `platforms/` — `desktop`, `android`, `ios`, `tvos`, `apple`, `apple-media`.
- `tools/genre-ontology/` — a **genre ontology dataset** pipeline (import audit
  docs preserved) — genre browsing is curated data, not raw tags.
- Architecture doc: `docs/architecture/0001-shared-runtime-thin-hosts.md` —
  shared runtime with thin platform hosts (OBSERVED from name; content not
  read in full).

**Audio engine: BASS** (proprietary freeware from Un4seen) — vendored per
platform, with SHA-256-pinned upstream archives
(`docs/bass-native-dependency-inventory.md`), BASSOPUS, BASSWEBM, optional
BASS_SSL. Codec add-ons registered process-wide (`platforms/desktop/build.gradle.kts:262`).
**Trade-off:** BASS gives gapless/crossfade/sample-rate matching across six
platforms cheaply, but it is a closed dependency (GPL linking exception
required; a licence you must obtain commercially) — the opposite bet from
Resonance's fully-open symphonia/cpal stack.

**Testing (OBSERVED):** **734 test files** (find count) — unit + platform
tests, a `tls-testkit`, Android TV soak fixtures, and a maintained
`docs/testing.md` verification matrix. CI implied by PR/acceptance workflow
docs; individual workflow files not enumerated (**UNKNOWN**).

**Documentation discipline** is the strongest of the four: a maintained
`docs/` tree with protocol, audit, provenance and acceptance documents
(`opensubsonic-api-audit.md`, `naviamp-connect-protocol.md`,
`bass-addon-usage-audit.md`, `genre-ontology-import-audit.md`, per-platform
acceptance reports).

## 3. Backend & Subsonic/OpenSubsonic integration (deepest of the four)

The project maintains its own **OpenSubsonic API audit**
(`docs/opensubsonic-api-audit.md`, 266 lines) recording 13 protocol decisions
with evidence — the single best competitor document in this audit:

- **Original audio:** `StreamQuality.Original` → `format=raw` for playback;
  original **downloads** use `/rest/download` (which guarantees original
  bytes), transcoded downloads use `stream` (`NavidromeProvider.kt:1659`,
  audit finding 2). Resonance does the playback half (`format=raw`); it uses
  the `download` endpoint for offline files too — parity here.
- **Scrobbling:** `playbackReport` extension when advertised, with a
  **persisted, timestamped fallback to `scrobble(submission=true)`** for
  qualifying listens (audit finding 3 — implemented after the audit). Offline
  submissions queue with original timestamps.
- **Binary-error hardening:** bounded-prefix inspection so an HTTP-200 XML/JSON
  API error can never be stored as an audio file (finding 4).
- **Playlist integrity:** preserves ordered duplicate occurrences; playlist
  replacement via `createPlaylist(playlistId, songId…)` with form-POST
  negotiation for large lists (findings 1 & 5 — they found a real Navidrome
  behaviour: omitting song IDs leaves contents unchanged).
- **Smart playlists:** rules authored client-side as JSON and written to the
  server (`NavidromeProvider.kt:2191` `put("rules", …)`); server-owned once
  saved. Capability gating throughout (gated features degrade, per site).
- Other: `getAlbumInfo2`, `topSongsByArtistId` negotiation, `timeOffset`
  seeks only when advertised, lyric preference order (structured → legacy),
  shared starred-response caching with mutation invalidation, radio fallback
  bounding.

**Auth:** salted-MD5 token flow like everyone else, plus **certificate-protected
connections** — client identities and private server CAs importable
(README; `tls-testkit` proves mutual-TLS is real code, not a claim).

## 4. Audio engineering

- **BASS-based playback** with: gapless, crossfade, ReplayGain,
  **sample-rate matching with configurable resampling quality**,
  **album/playlist playback profiles** (per-context playback settings), sleep
  timer with fade (UI test exists), waveform seekbar.
- **EQ:** present (settings UI tests reference mixer/free settings); issue
  #629 asks for a **normalization target loudness + output peak protection**,
  #683/#682 for **beat-tracked DJ transitions** — i.e. the audio ambition is
  ahead of shipping.
- **Visualizers:** reactive desktop visualizers incl. **native Metal/Skia
  shader translators** (`core/ui/…/NativeMetalShaderTranslator.kt`,
  `NativeSkiaShaderTranslator.kt`) — GPU-shader visualizers, the heaviest
  visual machinery seen in this audit.
- **Casting:** Google Cast picker exists (`NaviampCastPickerDialog.kt`;
  `cast-playback-plan.md`, `desktop-cast-plan.md`); DLNA/UPnP requested
  (#607). **Signal-path/lossless evidence view** requested (#609) — the EKO
  "SOURCE → OUTPUT" idea, also absent in Resonance.
- **What it does NOT do:** no bit-perfect/exclusive-mode claim anywhere
  (issue #609 asks for the evidence view — i.e. not built).

## 5. UI / UX teardown

- **Player size system is the signature idea:** five real layouts — Split
  (browse beside player), Full, Narrow, Compact, Mini bar — chosen by window
  size/display settings (site "Find your listening view" section, screenshots
  under `/tmp/opencode/audit/naviamp/shots/`). Resonance has only mini-bar +
  full overlay.
- **IA (site + UI file names):** Home · Library (albums/artists/tracks/genres/
  favorites/recently-added/recently-played/random/**every credited artist**)
  · Discovery (mixes, Sonic Mix/Path, radio, related, charts, releases,
  requests, artist monitoring) · Playlists + smart playlists · Internet radio ·
  Downloads/offline dashboard · Now Playing (Back To / Up Next / related
  queues) · Connect devices · Settings · account switcher (multi-account).
- **Theming:** album-art colors, Aurora gradients (site: "Aurora draws its
  gradient from the music's own colors"), blur/solid treatments, configurable
  metadata, compact layouts.
- **Known UX debt (their own issues):** connection editor lost to spontaneous
  reconnect (#727), hardcoded English strings bypassing i18n (#706), settings
  switches not exposed as toggles to a11y (#704), MediaSession text ignoring
  language (#669), Windows blank first launch (#493).

**Screenshots:** `/tmp/opencode/audit/naviamp/shots/` — player-full,
player-split, player-narrow, player-mini, compact-now-playing,
aurora-player, album-detail, artist-detail, library-artists,
offline-downloads, mix-builders.

## 6. Naviamp Connect (the most ambitious feature of the four)

`docs/naviamp-connect-protocol.md` (346 lines): local-network device control —
**mDNS `_naviamp-connect._tcp` discovery** (random instance IDs; no provider
data on the wire), **J-PAKE pairing**, **AES-256-GCM** framed TCP, versioned
envelopes with sequence numbers, capability negotiation, **authoritative
target-side snapshots with revision reconciliation**, idempotent request IDs,
queue occurrence IDs preserving duplicates, **authenticated stream URLs never
transferred** (target uses its own session), trusted resumption with
two-party freshness. Internal threat-model review 2026-09-04 (explicitly not
an independent audit). Stages 2–4 (account sync, QR pairing, trusted-device
management) are open issues (#714–#716).

## 7. Community feedback (91 open issues sampled)

Themes: connection/reconnect robustness (#727, #722), **audio ambition**
(#683 beat tracking, #682 DJ transitions, #629 loudness target, #609
signal-path view, #607 DLNA), offline correctness (#500 observed-vs-requested
format, #501 validate offline audio, #503/#703 storage budget), i18n/a11y
(#706, #704, #669), **Local Folder source** (#662, #623), packaging (#552
Flatpak, #493 Windows), iOS/macOS platform bugs (#701, #709).

## 8. Verdict

**Best at:** protocol rigor (self-audited OpenSubsonic behaviour with written
evidence — Resonance's `evidence-matrix` is the only peer), Connect remote
control with a real threat model, breadth (6 platform families, casting,
smart playlists, radio), player-size adaptivity, documentation discipline.

**Weak vs Resonance:** closed audio dependency (BASS) + GPL; no written design
canon (visual identity is rich but undocumented); star count/community small;
known i18n/a11y leaks in their own backlog; no local-first SQLite library
mirror like Resonance's sync model (**INFERRED** — storage modules target
playback/queue/downloads state; a full offline library mirror was not
evidenced, mark UNKNOWN).

**Top ideas worth adopting:**

1. **Five player layouts** driven by window size (Deliverable 9).
2. **OpenSubsonic self-audit as a maintained document** — Resonance has the
   evidence matrix; adding a protocol-behaviour audit would match.
3. **Playback profiles** (album/playlist/global playback settings).
4. **Connect-class remote control** — heavy; only worth it if multi-device is
   a product goal (P3).
5. **Observed-vs-requested audio format reporting** (#500) — honest quality
   display Resonance also lacks.
