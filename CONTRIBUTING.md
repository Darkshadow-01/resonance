# Contributing to Resonance

## Prerequisites

- **Node.js** 22+
- **Rust** stable (1.75+)
- **Tauri CLI** (`cargo install tauri-cli` or via npm `@tauri-apps/cli`)
- **System dependencies:** See [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)
- **Linux audio dev files**, for the native audio core (ADR-0005): `alsa-lib-devel` on Fedora, `libasound2-dev` on Debian/Ubuntu. cpal links ALSA on Linux, so a build fails at the link step without them — this is not optional any more.

## Development Setup

```bash
# Clone the repo (no public remote is configured yet — use your fork's URL)
git clone <your-fork-url> resonance
cd resonance

# Install JS dependencies
npm ci

# Start the dev server (frontend + Tauri)
npm run tauri dev
```

## Running Tests

```bash
# Frontend unit tests (Vitest)
npm run test

# End-to-end (Playwright)
npm run test:e2e

# Accessibility gate only (axe, WCAG 2.1 A/AA) — a subset of the run above
npm run test:a11y

# Rust unit tests
cd src-tauri && cargo test

# Type checking
npm run check
```

### End-to-end harness

`npm run test:e2e` starts `vite dev` on :1420 and drives Chromium against it. The app's
data layer talks to a Tauri IPC bridge that does not exist in a browser, so the suite
installs a shim on `window.__TAURI_INTERNALS__` (`tests/e2e/fixtures/shim.ts`) **before any
app script runs** — the real `@tauri-apps/api` client code executes against it, so specs
exercise the app's actual call paths rather than a stubbed parallel one. Two consequences
worth knowing before you add a spec:

- **Auth is fixture data.** `plugin:secure-storage|get_item` is answered from a seeded map
  (`servers` / `active_server_id` keys), so `AuthStore` sees a session and protected routes
  render. Opt out per-`describe` with `test.use({ tauriMock: { authenticated: false } })`.
- **A new IPC command needs a fixture.** Unmatched commands return `[]` and are logged; a
  global `afterEach` fails the test if the list is non-empty — that is what stops a missing
  fixture from silently rendering an empty page.

The suite walks 12 of the 15 routes (home, login, search, settings, playlists,
playlist/album/artist/genre detail, downloads, genres, and the 404 boundary) at two
viewports (1280×720 and 390×844), with screenshots written to
`test-results/screenshots/` (wiped at the start of each run). Network is allowlisted to
the dev server and the stubbed demo stream host `127.0.0.1:4533`; fonts are self-hosted.
Everything else — including the `cover://` artwork the Tauri path produces — is fulfilled
locally, so no test reaches the internet.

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

# Licence + supply-chain policy (needs cargo-deny; see deny.toml)
cargo deny --manifest-path src-tauri/Cargo.toml check licenses bans sources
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

Mobile builds are experimental. `.github/workflows/mobile.yml` builds Android debug artifacts (iOS is `continue-on-error`), but **no remote is configured, so it has never run**; nothing is verified on a device or emulator. Contributions affecting mobile targets must include the relevant local verification steps.

### Prerequisites

- **iOS:** macOS with Xcode 15+, `rustup target add aarch64-apple-ios`
- **Android:** Android SDK (API 34+; 36 verified), NDK (27.0.12077973 verified), JDK 17+
  (21 verified), `rustup target add aarch64-linux-android` (all four Android triples are
  installed on the reference machine)

### Building locally

```bash
# iOS (macOS only)
npm run tauri ios build

# Android — the env exports below are required: neither `java` nor ANDROID_HOME
# is on PATH by default, and there is no `local.properties` in gen/android.
export JAVA_HOME="$HOME/.sdkman/candidates/java/current"   # any JDK 17+ works
export ANDROID_HOME="$HOME/Android/Sdk"
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/27.0.12077973"
export PATH="$JAVA_HOME/bin:$ANDROID_HOME/platform-tools:$PATH"

# debug APK for one phone ABI (~222 MB; omit --target for all four ABIs, ~1.2 GB)
npm run tauri -- android build --debug --target aarch64
# → src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk
```

`--target` accepts `aarch64 | armv7 | i686 | x86_64`; omitting it builds all four. The
output file is named `app-universal-debug.apk` regardless — Tauri maps the target onto the
`universalDebug` Gradle flavour via `-PabiList=…`, so check `lib/` inside the APK rather
than trusting the filename. A debug APK is signed with the Android debug keystore and is
sideloadable; a `--debug` build also permits cleartext HTTP (see below).

### Checking the Android Rust link without Gradle

`npm run tauri -- android build` sets the NDK compilers up for you. When you only want to
verify that a Rust change still compiles _and links_ for Android, bypass Gradle and point
`cc` at the NDK by hand — `cargo` does not infer any of this:

```bash
NDKBIN="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
export PATH="$NDKBIN:$PATH"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$NDKBIN/aarch64-linux-android21-clang"
export CC_aarch64_linux_android="$CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER"
export CXX_aarch64_linux_android="$NDKBIN/aarch64-linux-android21-clang++"
export AR_aarch64_linux_android="$NDKBIN/llvm-ar"   # see below — the NDK ships no *-ar
cargo build --target aarch64-linux-android --lib
```

**`AR_…` is not optional and is easy to miss:** `rusqlite`'s `bundled` feature compiles
SQLite with `cc-rs`, which looks for `aarch64-linux-android-ar` — a name the NDK does not
ship (`llvm-ar` is the only archiver there). Without the export the build fails at the very
end with `failed to find tool "aarch64-linux-android-ar"`, after every crate has compiled.
Then check the result rather than assuming it:

```bash
"$NDKBIN/llvm-readelf" -d src-tauri/target/aarch64-linux-android/debug/libresonance_lib.so | grep NEEDED
"$NDKBIN/llvm-nm" --undefined-only …/libresonance_lib.so | grep -c 'std::__ndk1'   # expect 0
```

`NEEDED` should be `libandroid`, `liblog`, `libdl`, `libm`, `libc` with **no
`libc++_shared.so`** — cpal's `oboe` uses the static C++ runtime by default, so there is
nothing extra to package. The `nm` check is the one that matters: a non-zero count would
mean a C++ symbol left to fail at load time on the phone.

### Known limitations

- iOS blocks cleartext HTTP by default. Use HTTPS or configure `NSAppTransportSecurity`.
- Android 9+ blocks cleartext HTTP. Tauri allows it in debug builds only.
- Background audio is handled by `tauri-plugin-native-audio` (iOS: AVPlayer, Android: ExoPlayer). Lock screen controls and media session integration are intentionally excluded.
- `mobile.yml` exists but has never executed against a remote; the iOS job is `continue-on-error` until the toolchain stabilizes. No device/emulator evidence exists.

## Pull Requests

1. Create a feature branch from `master`.
2. Make your changes with tests.
3. Ensure all checks pass locally: `npm run lint && npm run check && npm run test && npm run format:check && cd src-tauri && cargo fmt -- --check && cargo clippy -- -D warnings && cargo test && cargo deny check licenses bans sources`. `ci.yml` is configured to run these checks on pull requests once a remote and branch protection exist — neither does today, so **local runs are the only gate right now**.
4. Open a PR with a clear description of the change.
