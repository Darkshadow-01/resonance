# CI and Release Operations

**Status**: Superseded in part — read the accuracy note below before trusting any figure here
**Scope**: `.github/workflows/ci.yml`, `.github/workflows/mobile.yml`, `.github/workflows/release.yml`
**Last updated**: 2026-10-05 (accuracy note); body reflects the 2026-09-30 snapshot

> **Accuracy note (2026-10-05, ticket 41):** the body of this document is a
> point-in-time snapshot of the three-job CI of 2026-09-30. Since then:
>
> - There are **three** workflow files — `ci.yml`, `mobile.yml`, **`release.yml`**
>   (release job publishes `SHA256SUMS.txt`; signing/updater keys remain deferred
>   per RELEASE.md).
> - `ci.yml` now runs **13 jobs + a `ci-success` aggregate required check**:
>   fmt, clippy, ts-check, lint, vitest, cargo-test, migration-test, **e2e**
>   (Playwright), cargo-audit, npm-audit, **cargo-deny** (licence +
>   supply-chain policy from `deny.toml`), build, secret-scan (gitleaks) — with
>   branch-protection guidance documented in the workflow header. The job tables
>   in §2 describe the old `frontend`/`rust`/`security-audit` shape.
> - The ⚠️ findings are stale: `format:check` is **clean**, `npm audit` reports
>   **0 high**, and the suite counts below (738 vitest / 228 cargo / 7 specs) are
>   now 1,400+ / 470+ / 129. **`ci.yml` itself is the source of truth.**

---

## 1. Branch assumptions

- The repository's working branch is **`master`** — not `main`. `git branch --show-current` returns `master`.
- There is **no git remote configured** (`git remote -v` is empty). No push and no pull request has ever been
  delivered to GitHub, so **neither workflow has ever executed remotely**. All CI status below is _static_
  (triggers inspected, YAML parsed locally), never _observed_ on GitHub.
- Both workflows are therefore written to trigger against **`master`** for `push` and, where filtered, for
  `pull_request` (a `pull_request.branches` filter matches the **base** branch of the PR, so a PR from any
  feature branch into `master` matches).
- Workflow files are committed-tracked and unmodified relative to HEAD except for the trigger correction
  described here.

---

## 2. Workflows and triggers

There are three workflow files: `.github/workflows/ci.yml`, `.github/workflows/mobile.yml`, and
`.github/workflows/release.yml` (release builds + `SHA256SUMS.txt`). _(On 2026-09-30 there were two —
see the accuracy note; §2.1's job table is the old three-job shape.)_

### 2.1 `ci.yml` — name: `CI`

| Trigger             | Configuration                                    | Runs when                                                                                                                                 |
| ------------------- | ------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------- |
| `pull_request`      | unfiltered (no `branches`)                       | Any PR opened/synchronized against **any** base branch. Not restricted to `main` — this trigger was already effective and was left as-is. |
| `push`              | `branches: [master]` (**changed from `[main]`**) | A commit is pushed to `master`. Previously filtered to `main`, which does not exist here, so the push trigger never matched.              |
| `workflow_dispatch` | unfiltered                                       | Manual run from the GitHub Actions UI.                                                                                                    |

Top-level permissions: `contents: read` (least-privilege, unchanged).

Jobs:

| Job              | Runner          | Steps (in order)                                                                                                                                                                                                                                                   |
| ---------------- | --------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `frontend`       | `ubuntu-latest` | `actions/checkout@v4` → `actions/setup-node@v4` (node 22, `cache: npm`) → `npm ci` → `npm run check` → `npm run lint` → `npm run format:check` → `npm run test` → `npm run build` → `npm audit --audit-level=high`                                                 |
| `rust`           | `ubuntu-latest` | checkout → `dtolnay/rust-toolchain@stable` (rustfmt, clippy) → `Swatinem/rust-cache@v2` (`workspaces: src-tauri`) → `cargo fmt -- --check` → `cargo check` → `cargo clippy --all-targets --all-features -- -D warnings` → `cargo test --all` (all in `src-tauri/`) |
| `security-audit` | `ubuntu-latest` | checkout → setup-node (node 22, npm cache) → `npm ci` → `npm audit --audit-level=high` → rust toolchain → `cargo install cargo-audit --locked` → `cargo audit` (in `src-tauri/`)                                                                                   |

Notes:

- `npm audit --audit-level=high` runs **twice** (in `frontend` and in `security-audit`). This duplication is
  pre-existing; it was not introduced or extended by this change set.
- All three jobs trigger off the same `on:` block — fixing the `push` branch filter wires every job to `master`.

### 2.2 `mobile.yml` — name: `Mobile CI`

| Trigger        | Configuration                                    | Runs when                                                                                                                                                                         |
| -------------- | ------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `push`         | `branches: [master]` (**changed from `[main]`**) | Commit pushed to `master`. Previously never matched.                                                                                                                              |
| `pull_request` | `branches: [master]` (**changed from `[main]`**) | PR whose **base** is `master`. Previously restricted to a `main` base branch, which never exists — so this trigger was effectively dead, unlike `ci.yml`'s unfiltered PR trigger. |

Top-level permissions: `contents: read` (**added** — the file previously had no `permissions:` block, leaving
the `GITHUB_TOKEN` scope at the repository default. This is a _tightening_, not a widening; neither job
publishes a release or uploads artifacts, so read-only contents access is sufficient).

Jobs:

| Job             | Runner                                                                         | Steps (in order)                                                                                                                                                                                      |
| --------------- | ------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `build-ios`     | `macos-latest` (`continue-on-error: true` — failures do not fail the workflow) | checkout → setup-node (node 22, npm cache) → `npm ci` → rust toolchain with iOS targets → rust-cache → `tauri-apps/tauri-action@v1` (`mobile: ios`, `--target aarch64-apple-ios`) with `GITHUB_TOKEN` |
| `build-android` | `ubuntu-latest` (`continue-on-error: false` — failures fail the workflow)      | checkout → setup-node → `npm ci` → rust toolchain with Android targets → rust-cache → JDK 17 (temurin) → Android SDK setup → `tauri-apps/tauri-action@v1` (`mobile: android`) with `GITHUB_TOKEN`     |

`GITHUB_TOKEN` here is GitHub's automatic per-run token, not a repository secret — no `secrets.*` values were
added, removed, or modified.

`ci.yml` and `mobile.yml` do **not** duplicate each other's jobs: `ci.yml` owns type-check/lint/format/unit
test/build/audit gates; `mobile.yml` owns only the iOS/Android bundle builds.

---

## 3. Local commands equivalent to each CI gate

These are the commands a developer runs locally to reproduce each CI step. All of them run on this machine;
none of them require GitHub.

| CI gate (workflow / job / step)           | Local equivalent                                                                                       | Baseline result (2026-09-30)                                            |
| ----------------------------------------- | ------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------- |
| `ci.yml` / `frontend` / `npm ci`          | `npm ci`                                                                                               | lockfile `package-lock.json` is tracked and in sync (used for baseline) |
| `ci.yml` / `frontend` / Type check        | `npm run check`                                                                                        | 0 errors / 0 warnings                                                   |
| `ci.yml` / `frontend` / Lint              | `npm run lint`                                                                                         | clean — 0 problems                                                      |
| `ci.yml` / `frontend` / Format check      | `npm run format:check`                                                                                 | ⚠️ 23 pre-existing files unformatted (see §5)                           |
| `ci.yml` / `frontend` / Unit tests        | `npm run test`                                                                                         | 738 passed / 0 failed                                                   |
| `ci.yml` / `frontend` / Build             | `npm run build`                                                                                        | build succeeds (used for baseline)                                      |
| `ci.yml` / `rust` / Formatting            | `cd src-tauri && cargo fmt -- --check`                                                                 | clean                                                                   |
| `ci.yml` / `rust` / Check                 | `cd src-tauri && cargo check`                                                                          | clean                                                                   |
| `ci.yml` / `rust` / Clippy                | `cd src-tauri && cargo clippy --all-targets --all-features -- -D warnings`                             | clean                                                                   |
| `ci.yml` / `rust` / Tests                 | `cd src-tauri && cargo test`                                                                           | 228 passed / 0 failed (baseline 215)                                    |
| `ci.yml` / `security-audit` / npm audit   | `npm audit --audit-level=high`                                                                         | ⚠️ **exit 1 — 2 high** (`node_modules/devalue`), pre-existing (see §5)  |
| `ci.yml` / `security-audit` / cargo audit | `cd src-tauri && cargo audit` (requires `cargo-audit` installed; reads tracked `src-tauri/Cargo.lock`) | not run locally in this pass                                            |
| `mobile.yml` / `build-ios`                | no local equivalent on Linux — requires macOS + Xcode                                                  | **GitHub-only** (see §4)                                                |
| `mobile.yml` / `build-android`            | no local equivalent wired — requires Android SDK/NDK + JDK toolchain                                   | **GitHub-only** (see §4)                                                |

Other package scripts available locally: `dev`, `preview`, `check:watch`, `lint:fix`, `format`,
`test:watch`, `test:coverage`, `test:a11y`, `tauri`. `test:e2e` is what the `e2e` job runs (a
required check), and `test:a11y` is a focused subset of it — `tests/e2e/a11y.spec.ts` walks the
rendered app with axe-core and is part of the same job rather than a second one.

### Lockfiles and quality-gate wiring

- `package-lock.json` is **tracked by git**, so `actions/setup-node`'s `cache: npm` resolves and `npm ci`
  (which requires a lockfile) will succeed.
- `src-tauri/Cargo.lock` is **tracked by git**, so `cargo audit` run with `working-directory: src-tauri`
  finds its lockfile.
- Every `npm run <x>` step in the workflows maps to an existing script in `package.json`
  (`check`, `lint`, `format:check`, `test`, `build` all exist).
- Every cargo step targets `working-directory: src-tauri`, where `Cargo.toml` lives.
- After the trigger fix, these gates execute on every push to `master` and on every PR (per §2 filters).

---

## 4. Checks that require GitHub execution (unverified here)

No remote exists, so **none of the following could be executed or verified**. Everything in this section is
statically inspected only — do not treat it as CI evidence:

1. **Workflow dispatch acceptance** — GitHub must accept the `on:` blocks as written (PyYAML parsing locally
   proves YAML validity, not GitHub's schema validation).
2. **Actual trigger matching** — whether a push to `master` or a PR into `master` actually starts the runs.
3. **Runner provisioning** — `ubuntu-latest`, `macos-latest` availability; macOS runner minutes for
   `build-ios`.
4. **Action availability/pinning** — `actions/checkout@v4`, `actions/setup-node@v4`,
   `actions/setup-java@v4`, `dtolnay/rust-toolchain@stable`, `Swatinem/rust-cache@v2`,
   `android-actions/setup-android@v3`, `tauri-apps/tauri-action@v1` resolving and behaving as expected.
5. **`npm audit` / `cargo audit`** — both need network access to advisory databases; results are
   time-dependent and environment-dependent.
6. **`cargo install cargo-audit --locked`** — compile time and toolchain compatibility on a clean runner.
7. **iOS/Android builds** — `tauri-action` mobile builds, Xcode/Android SDK availability, signing-less
   archive success.
8. **`security-audit` job overall** — never observed running.

---

## 5. Local gate status and findings not owned by this change set

Re-measured after the remediation pass (an earlier revision of this section described
24 format failures, a `src/routes/+layout.svelte` entry, and 2 lint errors — all three
are now **stale**; lint is clean and `+layout.svelte` is no longer in the list):

- `npm run lint` → **exit 0**, no findings. The 2 `no-undef` errors previously listed
  (`NowPlaying.svelte:22`, `+layout.svelte:32`) are fixed.
- `npm run format:check` → **exit 1**: **23** files fail Prettier — all
  `.agents/skills/**` (22) and `AGENTS.md`. `.github/workflows/*.yml` is **not** among
  them (both pass `prettier --check`). No application source fails.
- `npm audit --audit-level=high` → **exit 1: 2 high** vulnerabilities in
  `node_modules/devalue`. `package.json` and `package-lock.json` are untouched by the
  remediation pass, so these are pre-existing — but they will fail the `frontend` and
  `security-audit` jobs on their first run.
- Because `frontend` runs `format:check` and `npm audit` as hard steps, **CI will fail on
  `master` for those two reasons** — the trigger fix makes the gates _reachable_, not
  green. The 23 unformatted files are documentation/skill assets, not shipped code, so
  the failure blocks nothing user-facing; it is a hygiene gate.

---

## 6. Release, signing, and updater limitations

- **Release workflow exists but is unsigned.** `release.yml` builds on tag push / manual dispatch and
  publishes `SHA256SUMS.txt`; it deliberately does **not** sign or upload an updater artifact (see
  `RELEASE.md` for the enablement steps). No `bundle.signingIdentity`, no `plugins.updater`.
- **No code signing configuration.** `src-tauri/tauri.conf.json` has no `bundle.signingIdentity` and no
  macOS/Windows signing material; no signing secrets exist (and none may be invented).
- **No updater.** The Tauri config declares no `plugins.updater`, no `createUpdaterArtifacts`, and no
  updater endpoint/public key. Adding an updater workflow (signature keys, manifest generation, artifact
  hosting) was **explicitly excluded from this change set** and remains an open item.
- **No mobile artifact publishing.** `tauri-action` in `mobile.yml` is invoked without release/tag inputs,
  so it only compiles; artifacts are not uploaded or published.
- **No branch protection / required checks** can be configured or verified without a remote.
- **`mobile.yml` `build-ios` is `continue-on-error: true`** — an iOS build failure is visible but does not
  fail the workflow. Treat iOS status as informational until that policy is revisited.
- **Node/Rust version drift risk**: CI pins Node 22 and `rust-toolchain@stable` (floating). Local results
  were produced with the developer's installed toolchain; exact runner toolchain versions are unverified.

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
| 2026-10-14 | New §7: on-device Android runbook (dev-mode blockers, `custom-protocol` prerequisite, `adb reverse` tunnel, evidence/log commands); former §7 renumbered to §8. |
| 2026-09-30 | `ci.yml`: `push.branches` `main` → `master`. `pull_request` left unfiltered (already effective).                                                                |
| 2026-09-30 | `mobile.yml`: `push.branches` and `pull_request.branches` `main` → `master`.                                                                                    |
| 2026-09-30 | `mobile.yml`: added `permissions: contents: read` (tightening from repository default).                                                                         |
| 2026-09-30 | Document created (`docs/operations/` did not previously exist).                                                                                                 |
