# Contributing to Resonance

## Prerequisites

- **Node.js** 22+
- **Rust** stable (the workspace does not pin a `rust-version`, so use current stable)
- **Tauri CLI** (`npm ci` installs `@tauri-apps/cli`; a global `cargo install tauri-cli` is only an alternative)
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

The suite walks 13 of the 17 routes (home, login, search, settings, playlists,
playlist/album/artist/genre detail, downloads, genres, folders, queue, and the 404
boundary) at two viewports (1280×720 and 390×844). Screenshots are written to both
`evidence/screenshots/` (durable, gitignored, uploaded as a CI artifact) and
`test-results/screenshots/` (wiped at the start of each run, inlined in the HTML
report). Network is allowlisted to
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

- **Domain core:** Rust crate `resonance-core` (`src-tauri/core/`) — the Subsonic client, the
  local store, the sync engine, the queries. **No Tauri and no UI in its dependency graph**,
  and its public API pushes nothing: a shell reads what it wants, when it wants it
  ([ADR-0011](docs/adr/0011-tauri-free-domain-core.md)).
- **Shell:** SvelteKit (SPA mode) + Tailwind v4 + TypeScript, inside a Tauri 2 webview. The
  shell owns presentation; the core owns behaviour. The shell's `commands/` are the adapter:
  `#[tauri::command]` signatures and `State` injection, and nothing else.
- **Database:** SQLite with FTS5 (metadata only, no credentials)
- **Auth:** Subsonic token auth (MD5 password + salt), credentials in OS keychain

**Working on the core.** `cd src-tauri && cargo test -p resonance-core` runs the domain's own
tests; `cargo run -p resonance-core --bin probe -- albums` drives it headlessly against a
real server (credentials from `RESONANCE_SERVER_URL`, `RESONANCE_USERNAME`,
`RESONANCE_PASSWORD` — the probe never prints one). The core's rules: it never names a UI
type, never pushes, owns behaviour rather than presentation, and never resolves its own paths
(`CorePaths` in, `Core` out).

**What is in the core.** The Subsonic client, the local store, the sync engine, the queries,
the credential contract, the byte path, the cover cache, **the audio engine** (`audio/`:
decode, dsp, engine, output, resample, mix, source), **the queue's rules and persistence**
(`queue.rs`), **the player** (`player.rs`), **listening history** (`listening_history.rs`:
scrobble eligibility/retry queue and play-stat reconciliation), and **the rate-limit brake**
(`rate_limit.rs`). The engine takes a `TrackHandle` — an id, a bitrate cap and the
transcode flag — never a `stream://` URL: the URL is the webview's credential-free handle, and
the shell turns it into a track. The cover cache takes a _directory_; `paths::covers_dir`
resolves it, and it is the system's **cache** directory (covers are re-fetchable), unlike the
database, which lives in the data directory.

**The queue and the player are the core's, and a shell only asks.** `queue.rs` is a _value
type_ — the playing order, the order the user chose, the cursor, shuffle, repeat — and the
rules over them are its methods. `player.rs` is the engine, that queue, and the rule that
moves from one track to the next. A shell calls `play_album` and `play_next`; it never
decides what plays next, because a rule that lives in two places is a rule that drifts. The
queue never holds a stream URL: a persisted queue must not carry a credential.

The queue's rules were ported from `src/lib/stores/queue_manager.ts`, case for case, with the
TypeScript suite as the specification. **That copy is now deleted**: the Tauri shell holds the
core's `Queue`, and the webview asks it — `queue_next`, `queue_toggle_shuffle`, and ten more
commands in `src-tauri/src/commands/queue.rs`, each answering with the queue's snapshot.

So a queue rule is changed in **one** place: `src-tauri/core/src/queue.rs`, with its tests
there. The webview's client is `src/lib/stores/queue_client.ts`; it keeps the snapshot it was
last given, so the UI still reads the queue synchronously while the operations are round
trips.

Two fakes stand in for the shell, and neither is a second implementation of the rules: the
vitest double (`src/lib/stores/__tests__/fake_queue.ts`) and the e2e's fake shell
(`tests/e2e/fixtures/shim.ts`). If you add a queue command, add it to the e2e shim too — the
fixture fails any test whose page saw an unmatched command.

**Running the native shell.** `src-tauri/desktop/` is the first native UI: an
egui window over the core, with no webview. It reads the same database and the
same keychain entry as the app, so both shells see one library.

```bash
cd src-tauri && cargo run -p resonance-desktop
```

It resolves its paths the way the app's identifier does
(`$XDG_DATA_HOME/com.darkshadow.resonance`), or take `RESONANCE_DATA_DIR` to
point it elsewhere.

**Playing without a window.** The same shell, windowless, driving the same
`Command::PlayAlbum` the window's Play button drives:

```bash
cd src-tauri && cargo run -p resonance-desktop --play --seconds 12
```

It signs in to the stored server, syncs, lists the library, plays the first
album and prints what is playing as it plays — including the ReplayGain it
was opened with. `--play <album-id>` plays a particular album, and
`--replay-gain off|track|album` chooses the tags. This is how the native
shell is smoke-tested, and it found its own argument-parsing bug on the first
run — which is the argument for having it.

**Two things about the shell on this machine.** The egui window cannot open a
Wayland surface (KWin fails to allocate a swapchain), so run it on XWayland's
X11 display (`env -u WAYLAND_DISPLAY DISPLAY=:0`). And the server is a
container that has to be started by hand: `podman start navidrome`.

**The queue is the core's.** The webview asks the shell, the shell asks the core, and the
core answers — one implementation of the rules, in `src-tauri/core/src/queue.rs`, proved by
its own tests and by `src-tauri/tests/live_queue.rs` (the shell's path). A queue track
carries **no stream URL**: the webview keeps the resolved URL beside the queue and strips it
before handing a track over.

**The failure taxonomy is the core's too** — `src-tauri/core/src/playback_error.rs`'s
`classify` and `classify_engine_error`. The byte layer keeps the HTTP status
(`ByteError::NotFound` versus `ByteError::Unavailable`) because "the track is
gone" and "the server is gone" have different consequences: the first skips
the track, the second holds the queue. The causes, the fixed copy for each, and the policy for what to do about a
failure (retry once, try a transcode, hold the queue, skip) all live there, and the core's
player applies it — so a native shell behaves like the webview instead of inventing its own
failure path. The webview asks the core (`classify_playback_failure`) and applies the answer;
its own tests state the decision rather than re-deriving it, because the classification is
not the webview's business any more.

**The ReplayGain rule is the core's too** — `src-tauri/core/src/audio/dsp.rs`'s
`select_gain`. The mode (off / track / album) is the listener's preference, so it travels with
the question; the rule that picks the tag does not travel at all. The core's player applies
the gain itself, so the native shells play normalised, and the webview asks the core
(`replay_gain_decision`, by track id) for the same answer it has always used. If you change
the rule, change it in the core and in the core's tests.

**The audio is proved, not asserted.** `core/tests/engine_plays_a_track.rs`
and `core/tests/player_plays_an_album.rs` fetch a tone over a real socket
with real `Range` semantics, decode, resample and mix it, and then measure
the frequency that came out — 440 Hz in is 440 Hz out. The fixtures live in
`core::test_helpers::audio_mocks`, so a shell's test can use them too.

**Working on the keychain.** `src-tauri/keychain/` is the OS keychain as a
`CredentialStore`: the core defines the contract, the platform implements it. It writes the
**same keychain entry** the app's Tauri plugin writes — the product name as the service, the
plugin's prefixed key as the account — so the app and a native shell share one set of
credentials and nobody logs in twice. `cargo test -p resonance-keychain` exercises the real
Secret Service on this machine, and `cargo run -p resonance-keychain --bin keychain-probe --
login` is the end-to-end native flow.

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

Mobile builds are experimental. `.github/workflows/mobile.yml` builds Android debug artifacts (iOS is `continue-on-error`), but **no remote is configured, so it has never run**. The audio engine has been exercised on a physical Android device, but Android remains a development target, not a supported platform — see [ADR-0009](docs/adr/0009-android-support-status.md) for what is measured and what is missing. Contributions affecting mobile targets must include the relevant local verification steps.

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
- Playback uses `tauri-plugin-native-audio` in the foreground. Background audio, lock-screen controls, and a media-session service are **not implemented** (ADR-0006 records the intended design, ADR-0009 the support status).
- `mobile.yml` exists but has never executed against a remote; the iOS job is `continue-on-error` until the toolchain stabilizes. Device measurements exist for the engine (ADR-0009), but they are not a support claim.

## Pull Requests

1. Create a feature branch from `master`.
2. Make your changes with tests.
3. Ensure all checks pass locally: `npm run lint && npm run check && npm run test && npm run format:check && cd src-tauri && cargo fmt -- --check && cargo clippy -- -D warnings && cargo test && cargo deny check licenses bans sources`. `ci.yml` is configured to run these checks on pull requests once a remote and branch protection exist — neither does today, so **local runs are the only gate right now**.
4. Open a PR with a clear description of the change.
