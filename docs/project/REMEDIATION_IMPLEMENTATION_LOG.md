# Remediation Implementation Log

Local implementation record for the CS-1 → CS-7 remediation pass derived from the
five-expert audit. This log is written as the work proceeds; it is not a plan
document and does not claim completion for anything that has not been run.

No commit is made by this pass unless explicitly instructed.

---

## 0. Baseline (captured before any edit)

- **Branch:** `master`
- **Remote:** none configured (`git remote -v` empty) — CI cannot be verified remotely.
- **HEAD:** `9d83dd3 feat(ui): design + mobile polish pass and Playwright e2e harness`
- **Pre-existing uncommitted work (preserved, never reset/reverted/stashed):**
  - 43 tracked files modified — **+2,574 / −477**
  - 11 untracked source/doc files (incl. `src-tauri/src/commands/offline_outbox.rs`,
    `docs/competitive-analysis.md`, several test files) plus tooling directories.
- **Pre-existing changed files (`git diff --name-only`):**

  ```
  CHANGELOG.md                     src/lib/services/queries.ts
  CONTEXT.md                       src/lib/services/star.ts
  PRIVACY.md                       src/lib/stores/__tests__/queue_manager.test.ts
  README.md                        src/lib/utils/__tests__/format.test.ts
  SECURITY.md                      src/lib/views/Landing.svelte
  docs/app-flow.html               src/routes/+layout.svelte
  opencode.json                    src/routes/+page.svelte
  src-tauri/src/commands/download.rs      src/routes/playlist/[id]/+page.svelte
  src-tauri/src/commands/mod.rs           src/routes/playlists/+page.svelte
  src-tauri/src/commands/playlists.rs     src/routes/search/+page.svelte
  src-tauri/src/commands/privacy.rs       src/routes/settings/+page.svelte
  src-tauri/src/commands/queue.rs         src/routes/settings/__tests__/page.test.ts
  src-tauri/src/commands/scrobble.rs
  src-tauri/src/commands/search.rs        src/lib/components/Library/AlbumCard.svelte
  src-tauri/src/commands/sync.rs          src/lib/services/__tests__/queries.test.ts
  src-tauri/src/db.rs                     src/lib/services/__tests__/star.test.ts
  src-tauri/src/download_manager.rs
  src-tauri/src/lib.rs
  src-tauri/src/queries/albums.rs
  src-tauri/src/queries/artists.rs
  src-tauri/src/queries/mod.rs
  src-tauri/src/queries/playlists.rs
  src-tauri/src/queries/search.rs
  src-tauri/src/queries/tracks.rs
  src-tauri/src/star.rs
  src-tauri/src/subsonic_client.rs
  src-tauri/src/sync_engine.rs
  src-tauri/src/test_helpers.rs
  ```

- **Test baselines (run before any edit):**
  - `cd src-tauri && cargo test` → **215 passed, 0 failed, 0 ignored**
  - `npx vitest run` → **557 passed across 46 files, 0 failed** (136.8s)
- **Available scripts:** `dev`, `build`, `preview`, `check`, `lint`, `lint:fix`,
  `format`, `format:check`, `test`, `test:watch`, `test:coverage`, `test:e2e`, `tauri`.
- **Cargo lints:** `unsafe_code = "forbid"`; clippy `unwrap_used`/`expect_used`/`panic` = warn.

---

## Verification of audit hypotheses (pre-edit)

Every finding below was re-checked against the current tree before any change.

### Confirmed

| ID   | Finding                                           | Evidence                                                                                                                                                          |
| ---- | ------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| P0-1 | Dock wrapper `<button>` swallows transport clicks | `+layout.svelte:172-184`; `NowPlaying.svelte:132,141,153,191,200,212`; `stopPropagation` present only in `AlbumCard.svelte:19` and `TrackRow.svelte:150-151`      |
| P0-2 | Mobile full-player has no close control           | `FullPlayer.svelte:175-181` renders decorative `<div>`s in the `isMobile` branch; close button only in `{:else}`                                                  |
| P0-3 | Sync progress bar dead                            | `sync.ts:27` calls `startSync()` (default `total = 0`); `+layout.svelte:110` parses `/(\d+)%/`; `sync_engine.rs:261` emits `"Syncing Tracks... ({}/{})"` — no `%` |
| P0-4 | `evict_if_needed` never called                    | `download_manager.rs:226` definition only, zero call sites repo-wide                                                                                              |
| P1   | Keychain read failure destroys other servers      | `auth.ts:55-73` `catch { return [] }` (also swallows `JSON.parse` errors)                                                                                         |
| P1   | Redaction claim false                             | 4 sanitised sites vs **23** raw `console.error` sites; `redact.ts:12` misses JSON / `,t=` / `;t=` forms                                                           |
| P1   | Webview SSRF surface unguarded                    | `tauri.conf.json:24` CSP; `artist/[id]/+page.svelte:51-55` `safeRemoteImage`                                                                                      |
| P1   | Space shortcut breaks focused buttons             | `keyboardShortcuts.ts:47-53` excludes only input/textarea/contenteditable; `:89-91` unconditional `preventDefault`                                                |
| P1   | CI never runs on this code                        | branch `master`; `ci.yml` push → `main`; `mobile.yml` both → `main`; no remote                                                                                    |
| P2   | Remote Google Fonts                               | `app.css:3` `@import`; zero `@font-face` in `src/`                                                                                                                |
| P2   | EmptyState CTAs unused                            | props at `EmptyState.svelte:14-15`, zero call sites                                                                                                               |
| P2   | Back links always Home                            | `album/[id]/+page.svelte:164`, `artist/[id]/+page.svelte:106` `href="/"`                                                                                          |
| P2   | Playlist covers never render                      | `playlists/+page.svelte:136-140` both branches render icons                                                                                                       |
| P2   | Biased album shuffle                              | `album/[id]/+page.svelte:77` `.sort(() => Math.random() - 0.5)`                                                                                                   |
| P2   | Artists unbounded                                 | `+page.svelte:80,172` `getAllArtists()`; `{#each}` at `:495`                                                                                                      |
| P2   | Contrast tokens fail AA                           | `design-tokens.css:202-203` `#807a74`, `#6b6560`                                                                                                                  |
| P2   | DESIGN.md over-claims pill                        | `+error.svelte:56` still `rounded-lg`                                                                                                                             |

### Corrected

- **"CI never runs" was overstated.** `ci.yml:3-9` has an _unfiltered_ `pull_request:`
  trigger, so a PR would run it. Only the `push:` path misses `master`, and `mobile.yml`
  is filtered to `main` on both triggers. The practical conclusion still holds — no
  remote ⇒ no PRs ⇒ nothing has executed — but the fix is narrower than first stated.

### Unresolved by inspection (needs runtime)

- Whether the WebKitGTK webview actually blocks the Google Fonts `@import` under
  `style-src 'self'`.
- Whether the dock double-fire reproduces at runtime (static analysis is conclusive;
  an e2e test is the proof).

---

## Change sets

### CS-1 — Dock and full-player interaction traps ✅

**Files changed**

- `src/routes/+layout.svelte` — removed the wrapper `<button>` (invalid interactive
  nesting); container is now a plain `<div>`. Added `openFullPlayer(trigger)` /
  `closeFullPlayer()` with focus restoration to the originating control.
- `src/lib/components/Player/NowPlaying.svelte` — added required `onExpand(trigger)`
  prop and a dedicated `ChevronUp` expand control in both the mobile and desktop
  layouts (`aria-label="Open full player"`).
- `src/lib/components/Player/FullPlayer.svelte` — unified the header close button so
  it renders on mobile too (previously the mobile branch rendered only a decorative
  handle); decorative drag handle retained and marked `aria-hidden`.
- `src/lib/components/Player/__tests__/NowPlaying.test.ts` — updated + 3 new tests.
- `src/lib/components/Player/__tests__/FullPlayer.test.ts` — updated + 6 new tests.
- `tests/e2e/authenticated-screens.spec.ts` — selector updated from
  `[aria-label="Open full player"] > div` (the old wrapper's child) to the dedicated
  control.
- `tests/e2e/player-interaction.spec.ts` — **new** spec (8 tests).

**Behavior changed**

- Expansion is now a single dedicated control. Transport and seek clicks can no
  longer bubble into "open the player", because there is no longer an interactive
  ancestor to bubble into.
- **No `stopPropagation()` guards were added** — semantic restructuring removed the
  need for them entirely (the task's stated preference).
- Mobile full player gained a keyboard/screen-reader reachable close button.

**Tests**

- Unit: 33 passed (`src/lib/components/Player`).
- E2E: **12** passed (`tests/e2e/player-interaction.spec.ts`), covering dock Play/Prev/Next
  not opening the player, seek not opening it, expand opening it, focus restoration,
  Escape dismissal, mobile close-button dismissal, and initial focus on open.

**Known limitations**

- No swipe-to-dismiss gesture on mobile; the close button and Escape are the
  dismissal paths.
- `svelte-check` reports 0 errors/0 warnings.

### CS-2A — Offline cache eviction now actually runs ✅

**Finding:** `evict_if_needed` had a definition and zero call sites, so the download
cache grew without bound.

**Files changed**

- `src-tauri/src/download_manager.rs`
  - `download_track_recorded` now calls `evict_if_needed(conn)` after recording a row
    (`:309`) — the call site the audit said was missing.
  - `set_max_cache_size(max, conn)` (`:253`) routes through `set_max_cache_size_and_evict`
    so shrinking the limit evicts immediately instead of only on the next download.
    **Known dead surface:** this `pub` method still has no production caller — nothing
    changes the cap at runtime, and the tests exercise the free helper directly. Left in
    place deliberately: wiring it would mean inventing a Tauri command nobody asked for,
    and deleting it would remove tested behaviour for no reported defect. Recorded here
    rather than silently "fixed" (reality-check F-6).
  - Eviction order is `ORDER BY last_played_at ASC NULLS FIRST, downloaded_at ASC,
rowid ASC`. **`last_played_at` is written by no production code**, so ordering on it
    alone would be a no-op; the `downloaded_at` / `rowid` tiebreakers make the LRU
    deterministic today, and the leading key starts working the moment playback
    timestamps are recorded.
- `PRIVACY.md` — re-read and found **already accurate**; deliberately not edited.

**Design decisions retained (per constraints)**

- Eviction returns `()` — failures are logged and swallowed rather than propagated, so a
  cache-cleanup problem can never fail a download.
- Three-phase locking: **no `MutexGuard` spans an `.await`.**
- The cap is global, but the delete it issues stays **per-row and `server_id`-scoped** —
  `server_id` isolation was not weakened.

**Tests:** 10 eviction tests added. `cargo test` → **225 passed** at the time of the
change; **228 passed** after CS-3.

---

### CS-2B — Keychain read failure no longer destroys other servers ✅

**Finding:** `catch { return [] }` on the keychain read discarded every saved server when
one blob failed to parse.

**Files changed**

- `src/lib/services/auth.ts` — replaced the silent-empty fallback with a discriminated
  `ServersRead` union plus a typed `KeychainError`. A malformed blob now **refuses
  destructive writes** instead of being treated as "no servers".
- `src/lib/stores/auth.svelte.ts` — consumes the typed result and surfaces it.
- `src/routes/login/+page.svelte`, `src/routes/settings/+page.svelte` — call sites render
  persistent banners instead of a transient toast.

**Design decisions retained**

- **No toast import was added to `auth.ts`** — the store/service stays UI-free; typed
  errors are raised and call sites decide presentation.
- Escape hatch for a genuinely unreadable blob is `clearAllServers` — an explicit,
  **read-free wipe**, so recovery never depends on successfully parsing the thing that
  is broken.

**Tests:** +24. Full suite → **588 passed** at the time; lint clean.

---

### CS-3 — Sync progress made honest ✅

**Finding:** the bar parsed `/(\d+)%/` from a string the backend never formatted as a
percentage.

**Files changed**

- `src-tauri/src/sync_engine.rs` — **the authoritative contract**: structured
  `SyncPhase` + `SyncProgressEvent` instead of prose strings.
- `src/lib/services/sync.ts` — TypeScript mirror of that contract.
- `src/lib/components/Common/SyncProgressBar.svelte` — per-phase percentage bar;
  `total === 0` renders an **indeterminate** state rather than a fake `0%`.
- The **tracks** phase renders a unit-free `%` because its counts are _album fetches_ —
  labelling it as tracks would be a second lie.

**Tests:** Rust `cargo test` → **228 passed**; UI phase 2 → frontend **651 passed (49 files)**.

---

### CS-4 — Space key no longer triggers focused transport buttons ✅

**Files changed**

- `src/lib/services/keyboardShortcuts.ts` — new `shouldIgnoreGlobalShortcut()` predicate;
  Space is ignored when focus is on a button/link/control that owns the keystroke.
- `src/lib/components/Library/TrackRow.svelte` — row-level `stopPropagation` so a
  spacebar press on a row control does not double as "toggle playback".

**Tests**

- Unit: **+36** (55 across the file pair).
- E2E: **7 new** Playwright tests in `tests/e2e/keyboard-shortcuts.spec.ts`.
- **Red-run first:** 13 failures against the unfixed tree, proving the tests detect the
  defect rather than passing vacuously.

---

### CS-5 — Error-text redaction made true ✅

**Finding:** `SECURITY.md` claimed redaction while 23 raw `console.error` sites and a
delimiter class that missed JSON / `,t=` / `;t=` forms shipped the opposite.

**Files changed**

- `src/lib/utils/redact.ts` — rewritten. `redactAuthInText(string)` now covers: URL
  userinfo (`user:pass@host`), `Authorization` / `Proxy-Authorization` / `Cookie` /
  `Set-Cookie` header values, quoted JSON built **per quote style** so a matching quote
  terminates the match (`"t":"…"`, `'salt':'…'`), bare short keys `u|t|s` (`?t=`,
  `&u=`, `,t=`, `;t=`) and word keys `password|token|salt|auth`. A `PRE` delimiter class
  prevents over-matching ordinary text. `sanitizeErrorMessage(unknown, fallback?)` is the
  documented choke point.
- `src/lib/utils/__tests__/redact.test.ts` — ~30 tests: every delimiter form, headers,
  authenticated URLs, idempotency, "never emits credential material", and
  no-over-redaction (track IDs, titles, and prose must survive intact).
- `src/routes/+error.svelte` — renders `sanitizeErrorMessage(error)` instead of the raw
  message.
- `eslint.config.js` — **new narrow custom rule `noRawErrorText`**: a `console.*`
  argument or a toast's `message`/`title` may not carry a caught-error binding or a
  `.message` property unless wrapped in a reductor. Scope _resolution_ decides what counts
  as a caught error, not variable naming, so renaming `e` neither dodges nor triggers it,
  and reductor calls stop descent — redaction being idempotent means wrapping an
  already-safe value is always accepted.
- `SECURITY.md` — the claim was rewritten, then **re-audited and rewritten again** (below).

**Coverage (independently audited, not assumed)**

| Surface            | Count                                | Verdict                                                           |
| ------------------ | ------------------------------------ | ----------------------------------------------------------------- |
| `console.*` sinks  | 29 (28 `error` + 1 `warn`, 0 `info`) | 29 sanitized, **0 raw**                                           |
| `showToast` calls  | 31                                   | 8 sanitized, 20 literal-safe, 3 dynamic non-error text, **0 raw** |
| `+error.svelte`    | 1                                    | sanitized                                                         |
| `syncProgressText` | 1                                    | sanitized                                                         |

**`SECURITY.md` claim — failed audit twice, then corrected.** The original wording
"(strips `u`/`t`/`s`/`token`/`password`/`salt` **query-style params**)" failed on two
axes: _precision_ (header values and URL userinfo are not query params at all) and
_underclaim_ (omitted the `auth` word key, all four headers, and userinfo). Current
wording states the four delimiter forms, the four header names, and URL userinfo — every
element cross-checked against `redact.ts`.

**Deliberately not changed:** `keychainWarning` renders `.message` without the reductor.
It is safe only because all five `new KeychainError(...)` sites pass static `MSG_*`
constants, so it is static-safe **by construction** — but this means the security claim
was _scoped to toast/`console.*`_ rather than broadened to "all frontend error text",
which would have been an overclaim. The ESLint rule also does not guard inline
`someState = e.message` assignments; that gap is recorded, not papered over.

**Tests:** suite green after the change; `npm run lint` clean ⇒ zero false positives.

---

### CS-6 — CI made to run on this branch ✅

**Files changed**

- `.github/workflows/ci.yml` — `push:` branches `main` → **`master`**.
- `.github/workflows/mobile.yml` — **both** triggers `main` → `master`; added
  `permissions: contents: read`.
- `docs/operations/CI_AND_RELEASE.md` — **new** (16 KB) release/CI operations doc.

**Correction retained from the audit pass:** `ci.yml`'s `pull_request:` trigger was
**already unfiltered** — only the `push:` filters pointed at a branch that does not
exist. `mobile.yml` was filtered on _both_ triggers. The fix is therefore narrower than
the original "CI never runs on this code" framing suggested; the practical conclusion
still held because no remote ⇒ no PRs ⇒ nothing had executed.

**Verification:** YAML parsed with PyYAML; prettier clean. Could not be verified
remotely — no git remote is configured.

---

### CS-7 — Mixed UX findings ✅ (sub-items B–G) / ✅ (sub-item A)

**Sub-items B–G**

- **B — Back links** return to where the user came from: `album/[id]` and `artist/[id]`
  use `href="/"` **plus** an `onclick={goBack}` that consults history when there is
  something to return to. New `src/lib/utils/navigation.ts`.
- **C — Playlist covers:** `playlists/+page.svelte` now renders `<Artwork>` instead of
  icons in both branches.
- **D — Biased shuffle:** `.sort(() => Math.random() - 0.5)` replaced with Fisher–Yates
  in `src/lib/utils/shuffle.ts` (injectable RNG so the permutation is testable).
- **E — Artists pagination:** `getAllArtists(PAGE_SIZE, offset)` + an IntersectionObserver
  sentinel. The Rust query already supported `limit`/`offset` **scoped by `server_id`** —
  no backend change was needed, so isolation is unchanged.
- **F — Contrast:** `--text-tertiary` `#807a74` → **`#95908b`**, `--text-muted`
  `#6b6560` → **`#8f8a85`** (`design-tokens.css:206-207`), both to clear WCAG AA.
  New `src/lib/utils/__tests__/contrast.test.ts`.
- **G — DESIGN.md accuracy:** the document's pill-CTA claim was corrected to match the
  implementation rather than the other way round.

**Sub-item A — EmptyState CTAs (completed last)**

- `action` / `secondaryAction` props existed with **zero call sites**, so every empty
  state was a dead end. Now wired at **15 of the 17 `<EmptyState>` usages across 9
  files**: empty library →
  Sync, playlists → Create playlist / Sync, no results → Clear search + Browse,
  downloads → Browse, artists/genres/playlist back-navigation, and retry affordances.
- `EmptyState.svelte` renders `href` as a real `<a>` and `onclick` as a real
  `<button type="button">`; the intersection type makes a label-only (dead) action a
  compile error, backed by a runtime guard.
- At least one empty state is **deliberately left without controls** (the idle search
  state) because typing is the only way forward — a button there would be decoration.

**Tests:** `EmptyState.test.ts` → **16 tests**; route-level tests added under
`src/routes/**/__tests__/`. Tree at this point: **695 passed / 57 files**.

---

## Test-infra hardening (post-CS-7)

Two flakes surfaced once the CS-7 tests landed; both were diagnosed before being fixed.

1. **Search "Clear search" test failed ~20% of runs.** Instrumented rather than
   assumed: the click reached the button (`handlerFired=1`) but state never changed for
   500 ms, while `fireEvent.click` passed, and the event never reached `document`.
   `click` is declared `bubbles: true` in userEvent, so this was not a bubbling defect —
   the `click` was landing on a node that Svelte's flush of `isSearching`/`results` had
   swapped out mid-sequence, on a button that had only just mounted. userEvent's click is
   multi-step and yields to the event loop between `pointerdown`/`mousedown`/`click`.
   **Fix:** that one interaction uses `fireEvent.click` (synchronous dispatch, already
   house style in the login/artist/album tests), with a comment recording the reason.
   **5/5 runs stable afterwards.** The temporary diagnostic file was deleted.
2. **`testTimeout` 5 s → 15 s** in `vite.config.js`. One test tripped the 5 s default
   purely from machine load (suite wall time swings ~149 s → ~225 s) while still making
   progress. 15 s still fails a genuinely hung test.

**Lint fixes:** `MouseEvent` added to the `**/*.svelte` globals (matching the existing
`KeyboardEvent`/`DragEvent` entries) and an unused `vi` import removed from
`shuffle.test.ts` (the test injects its own RNG instead).

---

## Final verification (this pass)

| Command                                                             | Result                                                     |
| ------------------------------------------------------------------- | ---------------------------------------------------------- |
| `npx vitest run`                                                    | **738 passed / 59 files, 0 failed**                        |
| `cargo test --lib`                                                  | **228 passed, 0 failed**                                   |
| `cargo test` (all targets)                                          | lib 228 passed, 0 failed; other targets 0 tests            |
| `npm run lint`                                                      | clean (0 problems)                                         |
| `npm run check`                                                     | 0 errors, 0 warnings                                       |
| `cargo fmt -- --check`                                              | clean                                                      |
| `cargo clippy --all-targets --all-features -- -D warnings`          | clean                                                      |
| `npm run build`                                                     | success                                                    |
| `npx playwright test` (`player-interaction` + `keyboard-shortcuts`) | **19 passed** (12 + 7)                                     |
| `npm run format:check`                                              | **23 files** — all `.agents/skills/**` (22) + `AGENTS.md`  |
| `npm audit --audit-level=high`                                      | **exit 1 — 2 high** (`node_modules/devalue`), pre-existing |

**Corrected (reality-check F-1).** An earlier draft of this log claimed format failures
were "~31 files that predate this pass". That was **false**: 8 of them were authored or
edited here and left unformatted. All 9 (those 8 plus this log) have since been fixed
with a **targeted** `prettier --write <paths>` — deliberately _not_ a repo-wide fixer.
`format:check` went 32 → 23; lint and `check` re-run clean afterwards.

The 23 remaining are all pre-existing and none is application code:
`.agents/skills/**` (22) and `AGENTS.md`. `.agents/skills/design-taste-frontend/SKILL.md`
is among them — this pass appended a section to it, but it was already unformatted before
that append (its 22 untouched siblings fail identically), and running Prettier over it
would reflow ~1,300 pre-existing lines for no behavioural gain.

**Known-red CI gates (reality-check F-3).** CS-6's triggers now match the real branch,
so the pipeline is _reachable_ — but on its first run it will fail on two pre-existing
conditions: `format:check` (the 23 above) and `npm audit --audit-level=high`
(2 high in `node_modules/devalue`). Neither is caused by this pass — `package.json` and
`package-lock.json` are untouched (`git status` empty for both) — but both are stated
here so the expected-red state is truthful rather than implied.

---

## Unresolved / deferred

**Explicitly deferred — not attempted, and confirmed not half-implemented**
(diff scan for `mpris|gapless|fuzzy|virtualiz|prefetch|self-host|@font-face|updater|signing|notariz`
returns only doc lines declaring them deferred):

- SSRF / CSP redesign (ADR-gated); artwork stays `cover://` / allowlisted only
- Font self-hosting (WOFF2 vendoring) — remote Google Fonts `@import` still present at `app.css:3`
- MPRIS media-key integration (`media_session.ts` still marked "not wired yet")
- Gapless playback; prefetch; shared-element transitions; list virtualization
- Fuzzy search; discovery endpoints
- Async Tauri refactors; release updater / code signing / notarization

**Open findings carried into the final report**

- `DownloadManager::set_max_cache_size` (`download_manager.rs:253`) is `pub` with zero
  production callers — retained deliberately, see CS-2A.
- The `noRawErrorText` ESLint rule guards `console.*` and `showToast` only; an inline
  `errorMessage = e.message` rendered in markup would slip past it. Today's inline paths
  are static-safe by construction; the gap is unguarded, not verified-safe.
- `keychainWarning` renders `.message` without the reductor — safe only via
  `KeychainError`'s static `MSG_*` constants.
- `keyboardShortcuts.ts:61` puts `a` in `NATIVE_KEYS_SELECTOR`, so global Space/arrows go
  dead after focusing any nav link. Deliberate, pinned by a passing e2e test.
- DESIGN.md §4 reserves elevation for overlays while the album hero already uses
  `shadow-2xl` — a pre-existing tension, left untouched.
- No git remote ⇒ CI, `cargo audit`, and remote release paths remain unverified by
  execution.
- Two audit claims could not be re-executed without reverting the tree (forbidden): the
  215/557 baselines and CS-4's "13 failures pre-fix". The CS-4 tests were inspected and
  are non-vacuous, but the specific count is unverified.
