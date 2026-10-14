# 45 — Evidence capture + documentation reconciliation

Type: task
Status: open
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
