# Resonance

A private, offline-first Navidrome/Subsonic client for Linux. Built with SvelteKit + Tauri 2 (Rust).

> **Resonance — a warm, private, Linux-first Navidrome client with offline-first design and no telemetry.**

## Features

- **Library sync** — Artists, albums, tracks, playlists from your Subsonic server
- **Playback** — native Rust audio engine on desktop (symphonia decode + cpal output), with the webview `<audio>` element as a device-failure fallback and the native-audio plugin on mobile; queue management, shuffle, repeat, and Subsonic Jukebox Mode (`This Device` vs `Server Jukebox` remote server playback)
- **Search** — Full-text search via SQLite FTS5 and unified `Ctrl/⌘K` music + command spotlight
- **Offline downloads** — Cache tracks locally with a configurable folder, size cap, and retention period
- **Star/unstar** — Favorite items synced to server; offline toggles retry automatically
- **Multi-server** — Several saved servers with fully isolated local data (library, queue, scrobbles, downloads per server)
- **Offline mutation outbox** — Star toggles and playlist edits queue in SQLite (survive restart) and replay on reconnect with backoff (playlist conflicts are probed on the server, detected and discarded, never clobbered)
- **Ratings** — 0–5 star ratings from the track-row menu, persisted locally and synced to the server (offline ratings queue in the same outbox)
- **Smart playlists** — server-owned (smart) playlists are badged in the playlist list and degrade gracefully on servers that don't report them
- **Discovery surfaces** — Top Songs, Recently Played / Most Played, Random From Your Library, and a "Shuffle something" action on Home
- **Playback polish** — crossfade, ReplayGain, bitrate cap, and an opt-in vinyl mode for the full player; playback speed is available on controllers that support it (HTML fallback and mobile, not the desktop engine)
- **Lyrics** — OpenSubsonic `getLyricsBySongId` with a legacy `getLyrics` fallback, hidden when the server supports neither
- **Privacy defaults** — scrobbling is off until you turn it on, public servers are refused over plain HTTP (Require HTTPS on), and a LAN/loopback server needs one per-server cleartext acknowledgement that Settings can revoke
- **Keyboard shortcuts** — Space, arrows, M, sequence shortcuts (g→l, g→q), Ctrl/⌘K for the command palette, and a `?` overlay that lists them all
- **Desktop media integration** — Linux MPRIS (`org.mpris.MediaPlayer2.Resonance`) plus Windows SMTC & macOS Now Playing controls (`souvlaki`); unit-tested, **Windows/macOS CI verification pending**
- **Diagnostics** — a hidden `/diagnostics` page (command palette only) with local performance metrics, the sanitized webview error log, and a JSON export; process-local, nothing is uploaded

## Server capability detection

Resonance separates **assumed** from **detected** server behaviour:

- **Detected (probed per server):** OpenSubsonic extensions via `getOpenSubsonicExtensions` — lyrics UI requires `songLyrics`, ReplayGain settings require `replayGain`. A completed probe that returns no extensions gates the features off; a failed probe keeps them optimistically available until the next successful probe.
- **Assumed (Subsonic baseline):** token auth (`MD5(password+salt)`), streaming/download, `getAlbumList2`, `star`/`unstar`, playlists CRUD, `getStarred2`. Failures surface as errors rather than being hidden.
- **Non-fatal by design:** artist bio (`getArtistInfo2`), server-side favorites refresh, home play-history shelves — any of these may be missing on older servers; Resonance degrades quietly.

## Tech Stack

- **Domain core:** Rust (`resonance-core`) — the Subsonic client, the local store, the sync
  engine and the queries. No Tauri, no UI: see [ADR-0011](docs/adr/0011-tauri-free-domain-core.md).
- **Frontend:** SvelteKit (Svelte 5 runes) + Tailwind v4 + TypeScript (strict) — the Tauri
  shell's webview, and the first of the shells the core will have
- **Desktop:** Tauri 2 (Rust + webview)
- **Database:** SQLite (FTS5, WAL mode)
- **Auth:** Subsonic token auth (MD5), credentials in OS keychain

## Quick Start

```bash
# Install dependencies
npm ci

# Start dev server (frontend + Tauri)
npm run tauri dev
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for full setup instructions.

## Testing

```bash
npm run test          # Frontend (Vitest)
cd src-tauri && cargo test  # Backend
npm run check         # TypeScript
npm run lint          # ESLint
npm run format:check  # Prettier
npm run test:e2e      # Playwright (starts vite dev on :1420)
```

The Playwright run also writes the §13 evidence screenshots to
`evidence/screenshots/` (gitignored; CI uploads them as the
`evidence-screenshots` artifact) — [docs/evidence-matrix.md](docs/evidence-matrix.md)
says which test asserts each row and which rows stay unverified here.

## Platforms

- **Linux** (`deb`/`appimage`), **macOS** (`app`/`dmg`, arm64 & x64), and **Windows** (`nsis`/`msi`, x64) are configured with `bundle.targets: "all"` and a multi-OS `.github/workflows/release.yml` + `rust-desktop-matrix` CI job; Windows and macOS runner compilation awaits GitHub CI execution.
- **Android**: a **development target, not a supported platform** — see [docs/adr/0009-android-support-status.md](docs/adr/0009-android-support-status.md) for the decision and the four criteria that would change it. `mobile.yml` produces advisory debug builds; the Rust engine has been measured playing a real track on a physical device (tickets 59/60); what is missing is named in the ADR (Android logins do not survive a restart — ticket 49 — and background playback does not exist). No asserted test covers on-device execution.
- **iOS**: advisory builds only (`continue-on-error`), no device verification, and no support claim.
- Release binaries are **not code-signed**. The Tauri updater channel is signed (minisign) and opt-out; see [RELEASE.md](RELEASE.md).

## Documentation

- [CONTEXT.md](CONTEXT.md) — Domain glossary and architecture
- [CONTRIBUTING.md](CONTRIBUTING.md) — Development setup and code standards
- [SECURITY.md](SECURITY.md) — Security policy
- [PRIVACY.md](PRIVACY.md) — Data storage, retention, and deletion controls
- [RELEASE.md](RELEASE.md) — Release checklist, signing, and updater status
- [DESIGN.md](DESIGN.md) — Design canon and component rules
- [docs/adr/](docs/adr/) — Architecture Decision Records
- [docs/implementation-plan.md](docs/implementation-plan.md) — Feature roadmap
- [docs/eval.md](docs/eval.md) — Performance eval harness and baselines
- [docs/evidence-matrix.md](docs/evidence-matrix.md) — Verified / not-verified evidence matrix (§13)

## License

MIT
