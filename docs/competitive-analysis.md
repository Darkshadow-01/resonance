# Competitive Analysis — Subsonic/Navidrome clients

Researched 2026-09-25 from official sites, GitHub READMEs, and docs. Facts sourced; anything uncertain marked **Unverified**.

## 1. Navidrome web UI (bundled official client)

- **Platforms:** Web browser only (SPA served by the Navidrome server).
- **Offline downloads:** None documented.
- **Multi-account:** Server-side multi-user; single login session — it _is_ the server, no multi-server concept.
- **Queue:** Persisted to `localStorage` per browser; server API supports save/play-queue for cross-device resume.
- **Lyrics:** Synced lyrics from embedded tags; external `.lrc` not supported yet.
- **RG/EQ/scrobble:** ReplayGain via Web Audio gain node; no EQ; scrobbling done server-side (Last.fm, ListenBrainz, Maloja).
- **Tech:** React + Material UI; Go server; GPL-3.0.
- **UX:** Zero-install default player — capable browsing, modest player features; new UI on roadmap.

## 2. Feishin

- **Platforms:** Desktop (Win/macOS/Linux), hosted web build, self-host Docker.
- **Offline downloads:** None — open feature request since 2023, still pending. Art/metadata caching only.
- **Multi-account:** Multiple servers with manager + selector; per-server library isolation **Unverified**.
- **Queue:** Local queue; optional save-to-server; playback styles gapless **or** crossfade (3–15s curves); MPV backend has its own gapless handling.
- **Lyrics:** Synced + unsynced; OpenSubsonic Lyrics v2 word-level; LRCLIB fetch built in.
- **RG/EQ/scrobble:** Normalization + crossfade; no EQ advertised; scrobbles go to the _server_ only.
- **OpenSubsonic:** Lyrics v2, jukebox control, Navidrome smart-playlist editor.
- **Tech:** Electron + React; MPV or HTML5 backends; Umami analytics in web/Docker builds (opt-out env var).
- **License:** GPL-3.0, free. ~10k stars — the de facto active desktop Subsonic client.

## 3. Sonixd

- **Platforms:** Desktop only.
- **Status:** Maintenance mode since 0.15.4; repository archived Aug 2024 — rewritten as Feishin.
- **Offline downloads:** None (issue #10, deferred).
- **Multi-account:** Not documented; single-server login (**Unverified**).
- **Queue:** Large playlist handling; HTML5 crossfade; "gapless" is artificial via crossfade — README itself warns YMMV.
- **Lyrics:** Not advertised. Scrobbling to server only. Partial MPRIS.
- **Tech:** Electron + React; GPL-3.0.
- **UX:** Legacy power-user library management.

## 4. Symfonium

- **Platforms:** Android phone/TV/Wear/Android Auto. No official iOS or desktop app (**Unverified** if anything shipped since 2022 statements).
- **Offline downloads:** Full offline story — manual/auto downloads, whole-library cache, Wi-Fi-only, automatic offline mode.
- **Multi-account:** Aggregates multiple providers (Plex, Jellyfin, Navidrome, local, cloud) with separate synced databases per provider; license tied to a Google account.
- **Queue:** Multiple always-on queues with position/shuffle/repeat; **gapless playback advertised**.
- **Lyrics/EQ/RG:** Full lyrics; 5–256 band PEQ/GEQ, AutoEQ profiles, crossfeed; ReplayGain.
- **Scrobbling:** Calls the Subsonic scrobble endpoint so the _server_ scrobbles; no built-in direct Last.fm/ListenBrainz submission.
- **OpenSubsonic:** "Supports all OpenSubsonic additions relevant to Symfonium."
- **Tech:** Native Android, closed source; one-time purchase, license check phones home ~monthly.
- **UX:** Audiophile/power-user mobile player — Hi-Res/DSD, casting, extreme configurability.

## Where Resonance fits

Differentiation claims (grounded in the above):

| Gap in the field                                                                              | Resonance answer                                                                          |
| --------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------- |
| No desktop client offers offline downloads (Feishin request open since 2023, Sonixd archived) | Offline-first downloads with LRU eviction, per-server isolation, ownership-aware queues   |
| Feishin ships Umami analytics (opt-out); Symfonium phones home for licensing                  | Zero telemetry by design — verifiable, not a setting                                      |
| Multi-server switching without verified data isolation                                        | `server_id`-scoped local DB (ADR-0003): libraries, queues, scrobbles, downloads never mix |
| Sonixd's "gapless" is a crossfade hack; Feishin leans on MPV                                  | Native engine gapless seam via Symphonia+cpal (ADR-0005); HTML fallback is not gapless    |
| Linux desktop integration: Sonixd had partial MPRIS, Electron weight everywhere               | Tauri/Rust footprint; MPRIS shipped (unit-tested; live session unverified)                |
| Symfonium is paid + Android-only                                                              | Free, open source, Linux-first                                                            |

Honest non-goals: Android/iOS as supported platforms (Symfonium owns mobile), server-side scrobble submission (Navidrome already does it), competing with Feishin on breadth of OpenSubsonic surface today.
