# CI and Release Operations

**Status**: Current — reconciled against the workflow files on 2026-10-24
**Scope**: `.github/workflows/ci.yml`, `.github/workflows/mobile.yml`, `.github/workflows/release.yml`
**Last updated**: 2026-10-24

> **Accuracy note (2026-10-05, ticket 41; revised 2026-10-24):** the body below
> replaces the 2026-09-30 snapshot, which described the old three-job CI and
> stale local results. The workflow files are the source of truth; re-read them
> before changing any gate. Nothing here has been observed on GitHub — the
> repository still has no remote.

---

## 1. Branch assumptions

- The repository's default branch is **`master`** — not `main`. The working tree
  may be on a feature branch (it is currently `feat/p0-hardening`); feature
  branches are expected, and `ci.yml`'s `pull_request` trigger is unfiltered.
- There is **no git remote configured** (`git remote -v` is empty). No push and
  no pull request has ever been delivered to GitHub, so **none of the three
  workflows has executed remotely**. Everything in §2 is static inspection of
  the YAML, never observed CI evidence.
- All workflows are tracked and committed. `push` triggers target `master`;
  `mobile.yml`'s PR trigger is filtered to a `master` base (a
  `pull_request.branches` filter matches the **base** branch).

---

## 2. Workflows and triggers

There are three workflow files: `.github/workflows/ci.yml`,
`.github/workflows/mobile.yml`, and `.github/workflows/release.yml`.

### 2.1 `ci.yml` — name: `CI`

| Trigger             | Configuration        | Runs when                                           |
| ------------------- | -------------------- | --------------------------------------------------- |
| `pull_request`      | unfiltered           | Any PR opened/synchronized against any base branch. |
| `push`              | `branches: [master]` | A commit is pushed to `master`.                     |
| `workflow_dispatch` | unfiltered           | Manual run from the GitHub Actions UI.              |

Top-level permissions: `contents: read`. Concurrency is keyed on
`ci-${{ github.ref }}`; a newer push cancels in-flight PR runs, while runs on
`master` are never cancelled mid-flight.

The workflow header also documents the exact status-check names to tick in
branch protection: every job id below, or `ci-success` alone (it fails unless
every dependency succeeded).

| Job                   | What it runs                                                                  | Notes                                                                                          |
| --------------------- | ----------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------- |
| `fmt`                 | `cargo fmt -- --check` in `src-tauri/`, then `npm run format:check`           | Rust and Markdown/TS/JSON formatting share one gate.                                           |
| `clippy`              | `cargo clippy --all-targets --all-features -- -D warnings`                    | Subsumes `cargo check`; compiles every target/feature.                                         |
| `ts-check`            | `npm run check`                                                               | `svelte-kit sync` + `svelte-check`.                                                            |
| `lint`                | `npm run lint`                                                                | ESLint.                                                                                        |
| `vitest`              | `npm run test`                                                                | Vitest.                                                                                        |
| `cargo-test`          | `cargo test --all` in `src-tauri/`                                            | Full Rust workspace (Linux).                                                                   |
| `rust-desktop-matrix` | `cargo check` across `macos-latest` and `windows-latest`                      | Verifies desktop OS bindings (`souvlaki` SMTC/macOS Now Playing) compile cleanly.              |
| `migration-test`      | `cargo test --all migrat` in `src-tauri/`                                     | Re-runs the migration-filtered subset as its own red check.                                    |
| `e2e`                 | `npx playwright test`                                                         | Chromium + OS deps; uploads failure artifacts (14 days) and `evidence/screenshots/` (30 days). |
| `cargo-audit`         | `cargo audit` in `src-tauri/`                                                 | Installed from the prebuilt release; warnings do not fail, vulnerabilities do.                 |
| `npm-audit`           | `npm audit --audit-level=high`                                                | Reads `package-lock.json`; no `npm ci`.                                                        |
| `cargo-deny`          | `cargo deny --manifest-path src-tauri/Cargo.toml check licenses bans sources` | Pinned to 0.18.3; advisories are owned by `cargo-audit`.                                       |
| `build`               | `npm run build`                                                               | Production frontend bundle only; release bundles are built in `release.yml`.                   |
| `secret-scan`         | `gitleaks detect` over full history (gitleaks 8.30.1)                         | `fetch-depth: 0`.                                                                              |
| `ci-success`          | Verifies every job result is `success`                                        | `if: always()`; skipped/cancelled jobs also fail the aggregate.                                |

### 2.2 `mobile.yml` — name: `Mobile CI`

| Trigger        | Configuration        | Runs when                        |
| -------------- | -------------------- | -------------------------------- |
| `push`         | `branches: [master]` | A commit is pushed to `master`.  |
| `pull_request` | `branches: [master]` | A PR whose **base** is `master`. |

Top-level permissions: `contents: read`.

| Job             | Runner                                       | Steps (in order)                                                                                                                                            |
| --------------- | -------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `build-ios`     | `macos-latest` (`continue-on-error: true`)   | checkout → setup-node 22 → `npm ci` → Rust with iOS targets → rust-cache → `tauri-apps/tauri-action@v1` (`mobile: ios`, `--target aarch64-apple-ios`)       |
| `build-android` | `ubuntu-latest` (`continue-on-error: false`) | checkout → setup-node 22 → `npm ci` → Rust with four Android targets → rust-cache → JDK 17 → Android SDK → `tauri-apps/tauri-action@v1` (`mobile: android`) |

`GITHUB_TOKEN` here is GitHub's automatic per-run token. Neither job uploads or
publishes an artifact; the iOS failure is visible but does not fail the workflow.

### 2.3 `release.yml` — name: `Release`

| Trigger             | Configuration  | Runs when                       |
| ------------------- | -------------- | ------------------------------- |
| `push`              | `tags: ['v*']` | A version tag is pushed.        |
| `workflow_dispatch` | unfiltered     | Manual run from the Actions UI. |

A `build` matrix builds signed Tauri updater bundles across four desktop targets
(`linux-x86_64`, `darwin-aarch64`, `darwin-x86_64`, `windows-x86_64`), and a
downstream `publish` job merges per-target updater fragments into a unified
`latest.json`, writes `SHA256SUMS.txt` (plus optional detached GPG signature
`SHA256SUMS.txt.asc` when `RELEASE_GPG_PRIVATE_KEY` is configured), uploads the
`dist-artifacts/` workflow artifact, and attaches/creates the GitHub Release on
`v*` tags. OS code signing remains deferred when vendor signing secrets are
absent.

---

## 3. Local commands equivalent to each CI gate

These are the commands a developer runs locally to reproduce each CI step. All
commands target this repository; none require GitHub.

| CI gate (workflow / job)       | Local equivalent                                                                                   | Baseline (2026-10-24)                                   |
| ------------------------------ | -------------------------------------------------------------------------------------------------- | ------------------------------------------------------- |
| `ci.yml` / dependency install  | `npm ci`                                                                                           | lockfile is tracked and in sync                         |
| `ci.yml` / `fmt`               | `cd src-tauri && cargo fmt -- --check`; `npm run format:check`                                     | clean (the only prior failure, ADR-0005, was formatted) |
| `ci.yml` / `clippy`            | `cd src-tauri && cargo clippy --all-targets --all-features -- -D warnings`                         | clean                                                   |
| `ci.yml` / `ts-check`          | `npm run check`                                                                                    | 0 errors / 0 warnings                                   |
| `ci.yml` / `lint`              | `npm run lint`                                                                                     | clean — 0 problems                                      |
| `ci.yml` / `vitest`            | `npm run test`                                                                                     | 1,726 passed / 115 files                                |
| `ci.yml` / `cargo-test`        | `cd src-tauri && cargo test --all`                                                                 | 680 passed / 0 failed                                   |
| `ci.yml` / `migration-test`    | `cd src-tauri && cargo test --all migrat`                                                          | subset of the suite above                               |
| `ci.yml` / `e2e`               | `npm run test:e2e`                                                                                 | not run in this documentation pass (requires Chromium)  |
| `ci.yml` / `cargo-audit`       | `cd src-tauri && cargo audit`                                                                      | exit 1 — 9 vulnerabilities, 11 warnings                 |
| `ci.yml` / `npm-audit`         | `npm audit --audit-level=high`                                                                     | exit 1 — 2 high, 3 moderate, 2 low                      |
| `ci.yml` / `cargo-deny`        | `cargo deny --manifest-path src-tauri/Cargo.toml check licenses bans sources`                      | requires `cargo-deny` 0.18.3 locally                    |
| `ci.yml` / `build`             | `npm run build`                                                                                    | succeeds                                                |
| `ci.yml` / `secret-scan`       | `gitleaks detect --source .` (gitleaks 8.30.1)                                                     | requires gitleaks locally                               |
| `mobile.yml` / `build-ios`     | no local equivalent on Linux — requires macOS + Xcode                                              | **GitHub-only** (see §4)                                |
| `mobile.yml` / `build-android` | requires Android SDK/NDK + JDK toolchain; see `CONTRIBUTING.md`                                    | local build possible, but not exercised in this pass    |
| `release.yml` / `checksums`    | `npm run build`; `cd src-tauri && cargo build --release`; `sha256sum` over the collected artifacts | not run in this pass                                    |

Other package scripts available locally: `dev`, `preview`, `check:watch`,
`lint:fix`, `format`, `test:watch`, `test:coverage`, `test:a11y`, `eval`,
`eval:update`, `tauri`. `test:a11y` is the axe subset of the `e2e` job.

---

## 4. Checks that require GitHub execution (unverified here)

No remote exists, so **none of the following could be executed or verified**.
Everything in this section is statically inspected only — do not treat it as CI
evidence:

1. **Workflow dispatch acceptance** — GitHub's schema validation of the `on:`
   blocks (local YAML parsing only proves YAML validity).
2. **Actual trigger matching** — whether a push to `master`, a PR into `master`,
   or a `v*` tag actually starts the expected run.
3. **Runner provisioning** — `ubuntu-latest`, `macos-latest` availability;
   macOS runner minutes for `build-ios`.
4. **Action availability/pinning** — `actions/checkout@v4`,
   `actions/setup-node@v4`, `actions/setup-java@v4`,
   `dtolnay/rust-toolchain@stable`, `Swatinem/rust-cache@v2`,
   `android-actions/setup-android@v3`, `tauri-apps/tauri-action@v1`,
   `taiki-e/install-action@v2`.
5. **Advisory databases** — `npm audit` and `cargo audit` results are
   time-dependent and environment-dependent.
6. **iOS/Android builds** — `tauri-action` mobile builds, Xcode/Android SDK
   availability, signing-less archive success.
7. **Artifact upload** — the e2e failure/evidence artifacts, and the release
   checksum artifact.
8. **Branch protection** — required checks cannot be configured or verified
   without a remote.

---

## 5. Local gate status and findings not owned by this change set

Measured on 2026-10-24:

- `npm run lint` → **exit 0**, no findings.
- `npm run check` → **0 errors / 0 warnings**.
- `npm run format:check` → **clean** after formatting
  `docs/adr/0005-native-rust-audio-core.md` (the only file that failed; the diff
  was emphasis-only). `.prettierignore` still excludes the listed documentation
  and generated assets by design.
- `npm test` → **1,726 passed across 115 files**.
- `cargo fmt -- --check` → clean; `cargo test --all` → **680 passed**.
- `npm audit --audit-level=high` → **exit 1: 2 high, 3 moderate, 2 low**.
  `package.json`/`package-lock.json` were not changed in this pass.
- `cargo audit` → **exit 1: 9 vulnerabilities, 11 warnings**.
  `src-tauri/Cargo.lock` was not changed in this pass.

The two audit gates are the only currently red checks. They are dependency
findings, not documentation defects; remediating them requires lockfile and
possibly dependency-major changes, which are outside this cleanup.

---

## 6. Release, signing, and updater limitations

- **Release binaries themselves are unsigned when OS vendor secrets are absent.**
  `release.yml` builds installers across Linux, macOS (arm64/x64), and Windows
  (`x86_64`), signs Tauri updater bundles with `TAURI_SIGNING_PRIVATE_KEY` when
  present, generates multi-platform `latest.json` and `SHA256SUMS.txt` (plus
  optional `SHA256SUMS.txt.asc`), and creates/attaches the GitHub Release on
  `v*` tag pushes. OS vendor code signing (`APPLE_SIGNING_IDENTITY`,
  `WINDOWS_SIGNING_CERTIFICATE`) remains unconfigured by default.
- **No branch protection / required checks** can be configured or verified
  without a remote.
- **`mobile.yml` `build-ios` is `continue-on-error: true`** — iOS status is
  informational until that policy is revisited.
- **Node/Rust version drift risk**: CI pins Node 22 and
  `rust-toolchain@stable` (floating). The workspace does not pin an MSRV.

---

## 7. On-device Android run (local USB)

Verified manually 2026-10-14 on a physical Samsung SM-M526B (API 33, serial
`RFCR90X7R5Z`), app id `com.darkshadow.resonance`, activity `.MainActivity`.

### Why dev mode does not work here

- `tauri android dev` rewrites `devUrl` to the detected LAN IP on every run;
  `TAURI_DEV_HOST` is an _output_ the CLI exports for child processes (verified
  via `/proc/<pid>/environ`), not an input you can set.
- The host firewall (firewalld) drops all inbound traffic from the phone
  (`192.168.1.47` → `192.168.1.5`), including ICMP, so the webview can never
  reach the vite server. Optional Wi-Fi fix (user-run, sudo):
  `sudo firewall-cmd --permanent --add-rich-rule='rule family=ipv4 source address=192.168.1.47/32 port port="1420,1421,4533" protocol=tcp accept' && sudo firewall-cmd --reload`.

The working path is the asset-bundled debug build (also the faithful
production artifact — no network dependency):

```bash
export JAVA_HOME=$HOME/.sdkman/candidates/java/17.0.13-tem
export ANDROID_HOME=$HOME/Android/Sdk
npm run build                                   # frontend assets must exist
npx tauri android build --debug -t universal    # or -t aarch64
adb install -r src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk
adb shell am start -n com.darkshadow.resonance/.MainActivity
```

### The `custom-protocol` prerequisite (all build profiles)

`src-tauri/Cargo.toml` must keep `[features] custom-protocol =
["tauri/custom-protocol"]`. Without it `cfg(dev)` stays `true` in every
profile: `tauri build` (desktop releases in `release.yml` included) emits
binaries that load a dev server instead of bundled assets, and Android
webviews fail with `ERR_CONNECTION_REFUSED` against `http://tauri.localhost/`.
Proof lives in the cargo build dir: `output` shows `cargo:dev=false` with the
feature checked in (`cargo:dev=true` without it).

### Talking to a host Navidrome from the phone

```bash
adb reverse tcp:4533 tcp:4533   # tunnels die with the USB transport — re-run after every replug
```

Then use base URL `http://localhost:4533` in the app; the cleartext gate shows
its one-time loopback acknowledgment by design. Device-side HTTP gotcha:
`(printf 'GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n'; sleep 2) |
toybox nc -w 5 127.0.0.1 4533` — piping `</dev/null` gives an empty reply with
exit 0.

### Evidence and logs

```bash
adb exec-out screencap -p > evidence/screenshots/app-android-device.png
adb logcat --pid=$(adb shell pidof com.darkshadow.resonance)   # Tauri/Console + RustStdoutStderr tags
```

Rust `tracing` output is filtered at INFO on device — auth failures are read
from the server side instead (`podman logs --since 15m navidrome`). Mobile
keyboards append a trailing space on autocomplete; the login form trims
URL/username (never the password), so a stray space can no longer produce
Subsonic error 40.

---

## 8. Change log for this document / triggers

| Date       | Change                                                                                                                                                          |
| ---------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 2026-10-24 | Reconciled the body with the current three workflows: 13 jobs + `ci-success`, current job commands, local results, audit status, and release-artifact wording.  |
| 2026-10-14 | New §7: on-device Android runbook (dev-mode blockers, `custom-protocol` prerequisite, `adb reverse` tunnel, evidence/log commands); former §7 renumbered to §8. |
| 2026-09-30 | `ci.yml`: `push.branches` `main` → `master`. `pull_request` left unfiltered (already effective).                                                                |
| 2026-09-30 | `mobile.yml`: `push.branches` and `pull_request.branches` `main` → `master`.                                                                                    |
| 2026-09-30 | `mobile.yml`: added `permissions: contents: read` (tightening from repository default).                                                                         |
| 2026-09-30 | Document created (`docs/operations/` did not previously exist).                                                                                                 |
