# Resonance

A premium, private Navidrome/Subsonic client for Linux. Built with SvelteKit + Tauri 2 (Rust).

> **Resonance — a warm, private, Linux-first Navidrome client with offline-first design and no telemetry.**

## Features

- **Library sync** — Artists, albums, tracks, playlists from your Subsonic server
- **Playback** — HTML5 Audio with queue management, shuffle, repeat
- **Search** — Full-text search via SQLite FTS5
- **Offline downloads** — Cache tracks locally with LRU eviction
- **Star/unstar** — Favorite items synced to server
- **Keyboard shortcuts** — Space, arrows, M, and sequence shortcuts (g→l, g→q)

## Tech Stack

- **Frontend:** SvelteKit (Svelte 5 runes) + Tailwind v4 + TypeScript (strict)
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
rtk lint              # ESLint
```

## Documentation

- [CONTEXT.md](CONTEXT.md) — Domain glossary and architecture
- [CONTRIBUTING.md](CONTRIBUTING.md) — Development setup and code standards
- [SECURITY.md](SECURITY.md) — Security policy
- [docs/adr/](docs/adr/) — Architecture Decision Records
- [docs/implementation-plan.md](docs/implementation-plan.md) — Feature roadmap

## License

MIT
