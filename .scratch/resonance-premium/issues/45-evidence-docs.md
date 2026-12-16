# 45 — Evidence capture + documentation reconciliation

Type: task
Status: resolved
Priority: P0
Owner: testing-reality-checker, product-manager, technical-writer
Blocked by: - (42, 43, 44 all resolved 2026-10-14 — see their Resolution notes)

## Problem

Two obligations from the brief are unfinished:

1. **Evidence matrix (§13).** The required screenshots do not exist as a captured set for the
   new direction, and `test-results/screenshots/` is wiped by every Playwright run — so
   evidence is not durable.
2. **Claim reconciliation (§11).** Landing copy already carries one proven over-claim
   ("not transcodes"). README / CHANGELOG / SECURITY / PRIVACY / DESIGN / brand docs must be
   re-read against shipped behavior with the same skepticism, and any unsupported claim
   removed or weakened — including anything implying release signing, Android readiness, or
   encryption that is not implemented.

## Files to change

`.github/workflows/` (evidence artifact upload), `tests/e2e/evidence.spec.ts`,
`README.md`, `CHANGELOG.md`, `SECURITY.md`, `PRIVACY.md`, `DESIGN.md`,
`docs/brand-guidelines.md`, `docs/implementation-plan.md`, `RELEASE.md`,
`.scratch/resonance-premium/map.md`

## Implementation approach

- Add a durable evidence path (repo-relative, gitignored directory) and capture the §13
  matrix rows reachable in the harness: landing at 390/768/1024/desktop, home, search, album,
  player collapsed, player expanded, vinyl playing, vinyl paused, queue, settings, downloads,
  sync progress, empty, error, HTTP warning, focus-visible, mobile full player.
- For every row not reachable: record `Not verified in this environment` with the exact
  blocker (live Navidrome / Linux desktop session / Android emulator / signing credentials).
- Docs sweep: for each claim, mark **verified in code** / **verified by test** / **removed**.
- Nothing may be marked verified without a command output or a file:line.

## Acceptance criteria

- Screenshot set exists and covers every §13 row that is reachable.
- Every unreachable row states its blocker explicitly.
- No doc claims signing, Android readiness, encryption, or telemetry behavior we do not ship.
- Reality Checker signs the verified/unverified matrix.

## Tests required

Existing `privacy-docs.test.ts`-style guards extended to the claims actually at risk
(signing/updater/Android), so a future edit that re-adds an unsupported claim reddens CI.

## Resolution

Closed as **implemented, with signed exceptions** — the deliverable is a matrix
that distinguishes "asserted", "captured only", and "blocked", not one that
pretends everything ran.

**What exists now**

- `docs/evidence-matrix.md` — every reachable §13 item mapped to the exact test
  that asserts it (`evidence.spec.ts` line refs) or the exact blocker that makes
  it un-runnable here (no navidrome binary, display-less cargo tests, no
  network, unsigned local build). Header carries the regeneration command.
- New evidence rows captured and pushed to CI
  (`.github/workflows/ci.yml` → `evidence-screenshots` artifact, 30-day
  retention): the phone collapsed player, **sync in flight** (progress bar
  `aria-valuenow`, "Syncing albums… 240 of 500 albums", cancel), and both
  documented landing breakpoints 768×1024 and 1024×768 → 48 PNGs in
  `evidence/screenshots/` (gitignored; `test-results/` is wiped per run, so the
  new `captureEvidence` fixture writes both).
- Sync evidence required making the hang deterministic rather than racing it:
  opt-in shim flag `syncNeverCompletes` (hanging `start_sync` that still emits
  progress), instead of the previous guess-and-hope timing.
- Phone playback evidence required the shim to *model* the native-audio state
  Channel (flush-on-register, because `AudioController.setSrc` is `void` and
  `play` can beat `addStateListener`) instead of asserting around a player that
  stays paused.
- Doc-claim guards extended (`docs-claims.test.ts`, 27 assertions): FORBIDDEN
  covers signing/updater/Android/encryption/crash-reporting claims across
  README/SECURITY/PRIVACY/RELEASE/app-flow; REQUIRED covers the unsigned-build
  and plaintext-at-rest status lines and the matrix itself.
- README links the matrix from Testing.

**Product bug found and fixed en route**: `search input is focused on page load`
failed on a clean checkout — SvelteKit's `reset_focus` (body focus,
`preventScroll`) runs *after* mount effects on initial load and undoes
mount-time focus. The page now defers focus one macrotask with an
`activeElement === document.body` guard; the test was kept strict.

**Honest exceptions recorded in the matrix, not papered over**: library/browse,
queue, and album-detail screenshots stay `Not verified in this environment`
until navidrome is installable or the stub grows the payload shapes; Android
and code-signing rows stay blocked on toolchains this box does not have.

**Gates on this change** (2026-10-13):

- `format:check` 0 · `lint` 0 · `check` 0/0
- `vitest run` — 102 files, **1482 tests, exit 0**
- `playwright test` — **147 passed, exit 0**, 48 evidence PNGs
- `cargo test --all` — **475 passed, 0 failed**

Related: ticket 46 (found while modelling the player — `_unlisten` is called
as a function but `addStateListener` returns a `PluginListener`, so phone
re-sources throw at runtime).

**Reality Checker sign-off** (acceptance criterion): **SIGNED** — all 20
verified rows anchored on real titled assertions, all 48 referenced PNGs exist
and reconcile exactly to the capture calls, all 7 unverified blockers
corroborated by the repo with no e2e test covering them. Verdict pasted into
`docs/evidence-matrix.md` § Sign-off.
