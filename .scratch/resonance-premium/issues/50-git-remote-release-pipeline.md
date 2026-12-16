# 50 — No git remote: no PR flow, no CI, no signing secrets for the 60-day ship

Type: task
Status: ready-for-human
Priority: P0
Owner: project-manager-senior
Blocked by: -

## Problem

`git remote -v` is empty. Every commit in this effort is **local-only**, which
blocks the parts of the 60-day plan that the repo cannot do by itself:

- no pull-request flow (the working style is issue-first, PR-sized commits; today
  the only review surface is a commit on `master`)
- no CI running the gates — `cargo clippy -D warnings`, the Rust suite, vitest,
  Playwright, and the eval regression check all currently run only when a human
  or agent remembers to run them, so "the gates are green" is a claim about a
  local machine
- nowhere to put release secrets: the Android keystore, the F-Droid/`fdroidserver`
  publish key, and the Linux package signing keys (ticket 10's checksum/signing
  work has no runner to execute on)
- no off-machine backup of the history

This needs the owner: creating the remote and the accounts is a human action, and
so is choosing where the signing keys live.

## Files to change

`.github/workflows/*` (the jobs already exist for the most part; they need a
runner), `RELEASE.md` / `CI_AND_RELEASE.md`, and the remote configuration itself.

## Implementation approach

1. Owner creates the remote (the brief's "GitHub-native" reading) and pushes
   `master`; confirm history arrives intact and `.gitignore` keeps working
   (`replica/screens/`, build output, keystores).
2. Turn on the existing workflows as required checks and make the first PR-style
   change through them, so the flow is proven rather than assumed.
3. Decide and document where signing material lives — never in the repo; CI
   secrets, with the keystore files themselves only in a place the owner controls.
4. Note explicitly that until step 1 happens, every "gates: …" line in the
   CHANGELOG is a **local** gate result.

## Evidence required

1. `git remote -v` non-empty; `git push` succeeds; `git log origin/master` matches
   local.
2. A green CI run on a pushed commit, with the required-checks list screenshot or
   job URL recorded in the ticket.
3. Signing secrets configured (names + where they came from, never values), and
   `CI_AND_RELEASE.md` updated with the release-cut procedure that uses them.
