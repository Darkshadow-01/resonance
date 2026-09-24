# Contributing to Resonance

## Prerequisites

- **Node.js** 22+
- **Rust** stable (1.75+)
- **Tauri CLI** (`cargo install tauri-cli` or via npm `@tauri-apps/cli`)
- **System dependencies:** See [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)

## Development Setup

```bash
# Clone the repo
git clone https://github.com/resonance/client.git
cd client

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

## Stores and Services

Resonance uses a **factory + singleton** pattern for Svelte stores. Each store class accepts its dependencies via constructor injection, and a production singleton is exported for convenient import.

### Pattern

```ts
// auth.svelte.ts
export function createAuthStore(deps: AuthDependencies): AuthStore {
  return new AuthStore(deps);
}

// Production singleton — backward compatible
export const auth = createAuthStore(productionAuthDependencies);
```

### Production code

Import the singleton. This is the standard pattern and requires no migration:

```ts
import { auth } from '$lib/stores/auth.svelte';
import { downloads } from '$lib/stores/downloads.svelte';
import { toast } from '$lib/stores/toast.svelte';
import { syncProgress } from '$lib/stores/sync-progress.svelte';
import { runSync } from '$lib/services/sync-orchestrator';
```

### Test code

Construct stores with fake dependencies. This avoids module mocking and gives fine-grained control:

```ts
import { createAuthStore, type AuthDependencies } from '$lib/stores/auth.svelte';

function fakeDeps(): AuthDependencies {
  return {
    loadCredentials: vi.fn().mockResolvedValue(null),
    clearCredentials: vi.fn().mockResolvedValue(undefined),
    updateAuth: vi.fn().mockResolvedValue(undefined),
  };
}

const auth = createAuthStore(fakeDeps());
await auth.init();
```

For the sync orchestrator, use `runSyncWithDeps` with injected stores:

```ts
import { runSyncWithDeps } from '$lib/services/sync-orchestrator';

await runSyncWithDeps({ auth, toast, syncProgress }, { onSuccess: () => {} });
```

### Key invariants

- **AuthStore:** Call `init()` once at app startup (done in `+layout.svelte`). Constructor does not auto-init. Concurrent `init()` calls are safe.
- **DownloadStore:** Call `init()` once. Duplicate `init()` is a no-op (guards against duplicate Tauri event listeners). Call `destroy()` on teardown.
- **ToastStore / SyncProgressStore:** Pure state. No initialization needed.
- **Singleton exports are valid long-term.** No bulk migration of consumers is required.

## Mobile Builds (iOS / Android)

Mobile builds are experimental. Mobile CI is not currently configured in this repository. Contributions affecting mobile targets should include the relevant local verification steps.

### Prerequisites

- **iOS:** macOS with Xcode 15+, `rustup target add aarch64-apple-ios`
- **Android:** Android SDK (API 34+), NDK, JDK 17, `rustup target add aarch64-linux-android`

### Building locally

```bash
# iOS (macOS only)
npm run tauri ios build

# Android
npm run tauri android build
```

### Known limitations

- iOS blocks cleartext HTTP by default. Use HTTPS or configure `NSAppTransportSecurity`.
- Android 9+ blocks cleartext HTTP. Tauri allows it in debug builds only.
- Background audio is handled by `tauri-plugin-native-audio` (iOS: AVPlayer, Android: ExoPlayer). Lock screen controls and media session integration are intentionally excluded.
- Mobile CI is not currently configured. Local builds use `continue-on-error: true` behavior until the toolchain stabilizes.

## Pull Requests

1. Create a feature branch from `main`.
2. Make your changes with tests.
3. Ensure all checks pass locally: `npm run lint && npm run check && npm run test && npm run format:check && cd src-tauri && cargo fmt -- --check && cargo clippy -- -D warnings && cargo test`. CI will run these checks automatically on pull requests.
4. Open a PR with a clear description of the change.
