# Contributing to Aurora

## Prerequisites

- **Node.js** 22+
- **Rust** stable (1.75+)
- **Tauri CLI** (`cargo install tauri-cli` or via npm `@tauri-apps/cli`)
- **System dependencies:** See [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)

## Development Setup

```bash
# Clone the repo
git clone https://github.com/your-org/aurora.git
cd aurora

# Install JS dependencies
npm ci

# Start the dev server (frontend + Tauri)
npm run tauri dev
```

## Running Tests

```bash
# Frontend unit tests (Vitest)
npm run test

# Rust unit tests
cd src-tauri && cargo test

# Type checking
npm run check
```

## Code Quality

We enforce consistent style across the codebase:

```bash
# Lint (ESLint)
npm run lint

# Auto-fix lint issues
npm run lint:fix

# Format (Prettier)
npm run format

# Check formatting
npm run format:check

# Rust formatting
cd src-tauri && cargo fmt

# Rust linting
cd src-tauri && cargo clippy -- -D warnings
```

## Code Style

### TypeScript / Svelte

- ESLint + Prettier enforced via `eslint.config.js` and `prettier.config.js`.
- Strict TypeScript (`strict: true`, `noUncheckedIndexedAccess`).
- Svelte 5 runes (`$state`, `$derived`, `$effect`).
- 100 char print width, single quotes, trailing commas.

### Rust

- `cargo fmt` for formatting.
- `cargo clippy` with `-D warnings` for linting.
- `clippy::unwrap_used`, `clippy::expect_used`, `clippy::panic` set to `warn`.
- Prefer `map_err` over `unwrap` on `Mutex::lock()` to handle poisoned mutexes gracefully.

## Architecture

- **Frontend:** SvelteKit (SPA mode) + Tailwind v4 + TypeScript
- **Backend:** Rust via Tauri 2 IPC commands
- **Database:** SQLite with FTS5 (metadata only, no credentials)
- **Auth:** Subsonic token auth (MD5 password + salt), credentials in OS keychain

See `CONTEXT.md` for domain terminology and `docs/` for specs and ADRs.

## Pull Requests

1. Create a feature branch from `main`.
2. Make your changes with tests.
3. Ensure all checks pass: `npm run lint && npm run check && npm run test && cd src-tauri && cargo test && cargo clippy -- -D warnings`.
4. Open a PR with a clear description of the change.
