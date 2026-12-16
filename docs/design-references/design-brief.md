# Design Brief — Resonance UI pass

**v2, 2026-10-15 — re-anchored to the app-reference set.** §1–§11 are the **v1 record**: the pass
grounded in set A (the 2026-09 web-gallery census), executed and verified — phase 1 (tokens +
shared components + brand doc), phase 2 (screen = Home, floating pill nav), phases 3a–3c (album
detail → search → player), phase 3d (amber foreground AA sweep), phase 3e (14px body floor, Browse
filter pills, motion audit) and the mobile polish pass. Those phase logs and verification blocks
sit in §11 and are left as written: they are what happened.

**§12 is the v2 delta** — the direction the app-reference set (`sites.md`, `extracted/*`) added,
with the status of each item. Everything in §12 is either **shipped** with a test that fails if it
stops being true, or **specified** in `DESIGN.md` §9 and not built.

Requester decisions (v1): (1) _tokens + shared components first_, then a screen pass;
(2) rewrite `docs/brand-guidelines.md` to match `DESIGN.md` — done, now v2.0;
(3) phase 2 screen = **Home**, nav = **floating pill** (decision 11 confirmed over the
`DESIGN.md` §5 dock wording, which was updated).

Evidence base: **set B** (current canon) — `sites.md`, `extracted/{navibeat,ampsonic,mdvinyl-stage,
mdvinyl-android,applemusic-web}.md`; **set A** (archived measurement, still the basis of rows 1–15)
— `extracted/web-galleries/*`. Decisions: `decisions.md` (rows 1–15 on set A, rows 16+ on set B).

---

## 1. Objective

Give Resonance a UI pass that reads as _crafted_ rather than defaulted — measured against the
brand personality in `.impeccable.md` (confident, dark-first, quiet luxury, fast, technical) and
validated against what ten live reference sites actually ship, not against taste.

## 2. Design context

- **Audience**: self-hosters running Subsonic/Navidrome, on desktop (Tauri) and web.
- **Jobs**: browse a large personal library fast, start playback in ≤2 clicks, manage queue and
  downloads, read technical metadata (bitrate, codec, scrobble state) without visual noise.
- **Personality**: dark-first, quiet luxury, technical — Instrument Serif for expression, DM Sans
  for interface, JetBrains Mono for machine values. Confident, never loud.
- **Target screen**: decided at checkpoint — **tokens + shared components first** (executed
  in that order), then a screen pass on a screen to be nominated (see §11).

## 3. What the evidence shows (the five observations that matter)

1. **Dark UIs define cards with a hairline + a bg step, not with shadows.** amicro
   (radius 16 / `1px rgba(255,255,255,0.05)` / `#181818`, shadow none — 78/78), godly
   (16 / 1px / tinted fill, 100/100), threeui (`0 0 0 1px`, 15 hits), undraw (border-only). The only
   shadows in the sample are 4–8% alpha, two-layer (transitions 43/43, recent 97/100).
   _Resonance today: `--shadow-sm…xl` at 30–60% alpha, `AlbumCard` lifts `hover:-translate-y-0.5
hover:shadow-md`._
2. **One loud colour per screen.** 21st puts a single `rgb(0,51,255)` primary on an otherwise
   neutral page (100/100); aicss/curated use solid-pill + text-link pairs. Amber `#e8a43a` should
   behave the same way: one amber action in view, everything else neutral.
3. **Lists get a pill filter row and section headers carry a count.** transitions, skiper, amicro,
   threeui, curated, recent all do pills; aicss (`N components`, 16/16) and 21st put counts in
   section headers.
4. **Type does the hierarchy work at normal weights.** curated ships its h1 as
   _serif 36px w100, tracking −2px_ (100/100); godly 48/w500; aicss 72/w500/−2.16px. Bold display
   type appears on exactly one sampled site (undraw w800). Mono is reserved for metadata with
   positive tracking (threeui 11px/+0.66–0.88px, 100/100).
5. **Most of the sample fails the accessibility bar we should pass.** Invisible focus rings
   (21st `outline: none`, godly `none`, undraw transparent), missing skip links (6/10),
   amicro body contrast 4.12:1 (fails AA), no `prefers-reduced-motion` on recent and amicro.

## 4. Direction

**Quiet-luxury dark, editorial where it speaks, technical where it works.**

- Keep the warm charcoal ladder and amber/coral/teal — the dark references are neutral-to-warm
  (amicro `#121212`, threeui `rgb(5,6,8)`) and the warm-light reference (skiper
  `rgb(245,244,243)`) confirms temperature is the differentiator, not hue. No light mode.
- Structure comes from **surface steps + hairlines + type scale**, never from blur or heavy shadow.
- Deliberately _not_ copying: glassmorphism (DESIGN.md bans it; no sampled site uses
  `backdrop-filter` in its shell), 13px body (recent), pure-white shells, heavy display weights.

## 5. Typography

| Token            | Decision                                                                                                                             | Evidence                                                            |
| ---------------- | ------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------- |
| Display/headings | `--font-display` (Instrument Serif) at **30–36px, normal weight, tracking ≈ −0.05em**; page titles 30px, empty-state statements 36px | curated h1 36/w100/−2px (100/100), godly 48/w500                    |
| Body             | 16px desktop / 15–16px mobile; **hard floor 14px** for body copy; 12px only for meta                                                 | five sites at 16px; recent's 13px is the sample's worst readability |
| Meta/status      | `--font-mono` 11–12px, `letter-spacing: 0.06em`, muted colour — durations, bitrate, year, track #, sync state                        | threeui labels (100/100), skiper h3 mono (97/100)                   |
| Weight           | Interface stays 400/500; 600 only for interactive labels; no 700+ headings                                                           | curated 100–500, aicss 425–600                                      |
| Uppercase labels | `0.06–0.09em` positive tracking                                                                                                      | threeui `+0.66px`/`+0.88px`, 21st `+0.3px`                          |

## 6. Colour & surface

- No new hues. Surfaces stay `--color-surface-0…6`.
- **New token**: `--card-border: 1px solid rgba(255,255,255,0.06)` (threeui/amicro range 0.027–0.08).
- Muted text levels must clear **4.5:1 on `#141210`** — audit `--text-tertiary` / `--text-muted`
  (amicro's 4.12:1 failure is the warning).
- Amber is a _state_ colour (playing, primary action, focus ring), coral secondary, teal for
  complete/synced — modelled on aicss's green pair (bg `rgb(52,211,153)` / text `rgb(21,160,106)`).

## 7. Shape: radius, border, elevation

| Element                 | Now                                                                          | Decision                                                                | Evidence                                                                        |
| ----------------------- | ---------------------------------------------------------------------------- | ----------------------------------------------------------------------- | ------------------------------------------------------------------------------- |
| Album/media tile radius | token says 8px, `AlbumCard` actually uses `rounded-xl` (12px) — **mismatch** | standardise **12px**; hero/now-playing art 16px                         | aicss 12 (16/16), skiper/godly media 16 (100+100), recent 8 is the lone holdout |
| Card borders            | none (`--album-card-shadow: none`, no border)                                | add hairline `rgba(255,255,255,0.06)` + bg step                         | amicro 78/78, godly 100/100                                                     |
| Shadows                 | `0 4px 12px rgba(0,0,0,0.4)` etc., used on card hover                        | **overlays only** (menus/sheets/toasts), softened to two layers at 4–8% | transitions 4%/6% (43/43), recent 6%/7% (97/100)                                |
| Card hover              | `hover:-translate-y-0.5 hover:shadow-md`                                     | **drop the lift**; use bg step + hairline brightening                   | no sampled gallery lifts its cards                                              |
| Pills                   | used already                                                                 | keep for filters and secondary actions                                  | 6 of 10 sites                                                                   |

## 8. Motion

- Keep `expo-out 140–180ms` (DESIGN.md) — the references' chrome transitions are equally short.
- **Add `@media (prefers-reduced-motion: reduce)`** in `src/app.css` (8/10 sampled sites ship one).
- Decorative/ambient motion (visualiser, artwork parallax) starts **on explicit trigger**, mirroring
  transitions.dev's per-card `Animate` button (43/43) rather than autoplaying.
- Hover feedback = colour/border change, not elevation (per §7).

## 9. Component plan (reuse first — these already exist)

| Component                            | Current state                                                   | Change                                                                       | Decisions |
| ------------------------------------ | --------------------------------------------------------------- | ---------------------------------------------------------------------------- | --------- |
| `Common/Heading.svelte`              | generic heading                                                 | serif display spec from §5, size variants                                    | 8         |
| `Common/AlbumCard.svelte`            | `rounded-xl` + lift/shadow on hover, focus ring present         | remove lift, add hairline, align token to 12px, keep focus ring              | 2, 3, 4   |
| `Common/Artwork.svelte`              | square art                                                      | 12px grid / 16px hero radius variants                                        | 3         |
| `Library/TrackRow.svelte`            | `rounded-lg`, `hover:bg-white/[0.04]`, `text-sm`/`text-xs` meta | meta → mono 12px + tracking; keep 4% hover bg (matches amicro/threeui hover) | 9, 10     |
| `Common/Sidebar.svelte`              | 260-ish rail, uses `--font-display` already                     | confirm active-state highlight + counts (threeui/godly pattern)              | 5, 9      |
| `Common/BottomNav.svelte`            | exists                                                          | floating pill treatment on mobile                                            | 11        |
| `Player/NowPlaying.svelte`           | —                                                               | one amber primary action; mono readouts (time/bitrate)                       | 7, 9      |
| `Common/EmptyState.svelte`           | —                                                               | two-tone/serif statement (aicss + curated pattern)                           | 8         |
| `Common/Skeleton*.svelte`            | —                                                               | untouched unless radius changes demand it                                    | 3         |
| _New_: `Common/SectionHeader.svelte` | does not exist                                                  | label + count + trailing action                                              | 5         |
| _New_: filter pill row               | scattered chips                                                 | single pill component with counts                                            | 6         |

## 10. Accessibility bar (non-negotiable, and better than most references)

1. Visible `:focus-visible` ring — amber 2px / 2px offset (21st, godly, undraw all fail this).
2. Skip-to-content link in `+layout.svelte` (only 4/10 sampled sites have one).
3. Contrast ≥4.5:1 for all text on `#141210`, ≥3:1 for large display type.
4. `prefers-reduced-motion` honoured globally.
5. Every icon-only control gets an accessible name (21st: 22 unnamed buttons; godly: 49 unnamed links).
6. Body text floor 14px; touch targets ≥44px on mobile.

## 11. Rollout, files, open questions

### Checkpoint decisions (2026-09-27)

- **Rollout:** tokens + shared components first, then a screen pass. ✅ executed in that order.
- **`docs/brand-guidelines.md`:** rewritten to match `DESIGN.md` (now v2.0). ✅
- **Radius standardisation 8px → 12px** and **no light mode / no glassmorphism**: confirmed
  implicitly by the approval; applied. _(Glass superseded by ADR-0008 — `DESIGN.md` v3 §2.)_

### Implemented in this pass

| Area                                                                 | Change                                                                                                                                                                                                                                                                                                                                                                         |
| -------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `src/design-tokens.css`                                              | Softened `--shadow-sm…xl` to two-layer 4–8% alpha; `--album-card-radius` 8→12px (`--radius-xl`); new `--album-card-border` / `-hover`, `--artwork-radius`, `--artwork-radius-hero` (16px), `--meta-*` (mono label scale); legacy `--glass-*` tokens deleted. (The `--focus-ring` shadow token added here was removed in the review round — it had no consumers; see phase 3f.) |
| `src/app.css`                                                        | `@theme` shadow scale (so Tailwind `shadow-*` utilities match the token scale — verified in built CSS); new `.meta` and `.text-2xs` utilities (`text-2xs` previously generated **no** font-size because `--text-2xs` lives outside `@theme`)                                                                                                                                   |
| `Library/AlbumCard.svelte`                                           | Removed hover lift + `shadow-md`; hairline border + bg-step hover via tokens; radius/artwork from tokens                                                                                                                                                                                                                                                                       |
| `Library/TrackRow.svelte`                                            | Index + duration now `.meta` (JetBrains Mono 12px, `+0.06em`, tabular)                                                                                                                                                                                                                                                                                                         |
| `routes/+page.svelte`                                                | All 10 section headers → `SectionHeader` (serif normal weight + mono count + action); greeting h1 → `.heading-2.heading-serif` (was `font-bold`); artist tiles: no lift, hairline hover                                                                                                                                                                                        |
| `Common/SectionHeader.svelte`                                        | **New** — label + mono count + trailing action (aicss/21st/skiper pattern)                                                                                                                                                                                                                                                                                                     |
| `Player/FullPlayer.svelte`, `NowPlaying.svelte`, `QueuePanel.svelte` | Time/duration readouts → `.meta` mono                                                                                                                                                                                                                                                                                                                                          |
| `Common/Artwork.svelte`                                              | Hover play affordance: frosted white blur → solid amber circle w/ charcoal glyph (removes a `backdrop-filter`, per DESIGN.md §7)                                                                                                                                                                                                                                               |
| `ToastContainer.svelte` / `SyncProgressBar.svelte`                   | Dropped dead `glass` class; sync bar now solid Surface 1                                                                                                                                                                                                                                                                                                                       |
| `DESIGN.md` §4 Cards                                                 | Updated to the implemented hairline/no-lift spec with evidence citation                                                                                                                                                                                                                                                                                                        |
| `docs/brand-guidelines.md`                                           | **Rewritten v2.0** — values verified against tokens + DESIGN.md; voice/messaging preserved; logo section flagged (no `logo-*.svg` exists in repo)                                                                                                                                                                                                                              |

**Already satisfied (verified, not changed):** `:focus-visible` amber ring 2px/2px offset
(`src/app.css:138`), skip-to-content link (`+layout.svelte:137`), `prefers-reduced-motion`
global suppression (`src/app.css:39`), heading system with Instrument Serif 400 italic.

**Scope of this pass:** the changes documented here are presentation only — Rust/Tauri
backend, stores and data flow are untouched _by this pass_. The working tree additionally
carries a separate, pre-existing uncommitted workstream (multi-server `server_id` scoping,
the durable offline outbox, `capabilities` probing, route guards) that arrived in the tree
before phase 1 and is **not** part of this brief's changes; it needs its own review and
should ideally be committed separately. (Raised by the review round — see phase 3f.)

**Verification:** `npm run lint` ✅ · `npm run check` (0 errors/warnings) ✅ ·
`npm run test` (43 files, 541 tests — including the new `BottomNav.test.ts` pill
assertions) ✅ · `npm run build` ✅ · built CSS audited
(`.meta`, `.text-2xs`, softened `shadow-*`, `--album-card-border*` all emitted; zero `glass`).

### Phase 2 — Home screen + floating pill (2026-09-27, requester: "home, floating pill")

| Area                          | Change                                                                                                                                                                                                                                         |
| ----------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `Common/BottomNav.svelte`     | Full-bleed dock → **floating pill**: `left-3 right-3`, `bottom: calc(0.75rem + env(safe-area-inset-bottom))`, rounded-full, Surface 1 + hairline + soft `--shadow-lg`, amber active chip, 56px min item width, ~66px tall (≥44px targets kept) |
| `Player/NowPlaying.svelte`    | Mobile mini-player `bottom: 3.5rem` → `5.5rem` (sits above the pill)                                                                                                                                                                           |
| `routes/+layout.svelte`       | Mobile main padding without a track 4rem → 5.5rem so content clears the pill                                                                                                                                                                   |
| `DESIGN.md` §5                | "Bottom Navigation Dock" → **Floating Pill Navigation Dock** with exact insets; mini-player offset updated — decision 11 now canon                                                                                                             |
| `routes/+page.svelte` (Home)  | Artists-tab tiles gained the missing hairline (were the only tiles without one); loading skeleton radius 8px → `--album-card-radius` (12px)                                                                                                    |
| `Common/SectionHeader.svelte` | Trailing "See All" action is now neutral `text-secondary` with amber hover/focus — restores decision 7 (one amber action per view; amber otherwise reserved for states)                                                                        |

**Open questions at this point (all since closed — see phases 3a–3e):**

1. **Next screen** after Home — Album detail (decision 7's two-pane rail), Search (decision 6
   filter pills — the last unbuilt component), or Player (decision 7's single amber CTA audit).
2. **Filter pill row (decision 6)** — no shared chip component exists yet; Search results is
   the natural first home.
3. Home visual pass expected but no code change: `shadow-lg` play buttons now use the soft
   scale automatically.

### Phase 3a — Album detail (2026-09-27, requester: "album and then search and then player")

Screen 3 of the requested order. Evidence: decision 14 (two-pane + key-value rail),
decision 8 (serif display heading), decision 9 (mono metadata), decision 7 (one amber
action), decision 3 (hero art 16px).

| Area                               | Change                                                                                                                                                                                                                                                                                 |
| ---------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `routes/album/[id]/+page.svelte`   | **Two-pane grid `[13.5rem_1fr]`** (recent.design's 220px `aside` rail): sticky left key-value rail — `Released / Genre / Tracks / Runtime`, `.eyebrow` labels + `.meta` values, hairline-separated rows; right pane = artwork + info + track list. Mobile stacks hero → rail → tracks. |
| — same                             | `h1` was `text-4xl/5xl font-black` (900) → `heading heading-1 heading-serif` (normal weight, italic, 28–44px clamp); eyebrow "Album" was `text-xs font-semibold uppercase tracking-widest` → `.eyebrow` (11px mono)                                                                    |
| — same                             | `2024 · 12 songs · 48 min` sans meta line removed — replaced by the rail (mono, decision 9). Artist line 18px → `text-base` (15px)                                                                                                                                                     |
| — same                             | Track-list header `grid-cols-[2.5rem_1fr_3.5rem_2.5rem] text-xs` (misaligned with rows by up to 16px) → same fixed template as `TrackRow` + `.eyebrow` labels; list radius `rounded-xl` → `--radius-xl` (tokenised)                                                                    |
| — same                             | Play button keeps the sole amber slot (decision 7); Shuffle stays `white/8%` pill; download/heart ghost. Artwork `rounded-xl` → `rounded-[var(--artwork-radius-hero)]` (16px)                                                                                                          |
| `Library/TrackRow.svelte`          | Grid columns `auto 1fr auto auto` → **fixed** `[2rem_minmax(0,1fr)_3.5rem_4.5rem]` so every header row can align exactly; duration `text-right`; action cluster `w-full justify-end`. Verified 22px+22px+18px icons + 8px gaps = 72px = 4.5rem column.                                 |
| `routes/artist/[id]/+page.svelte`  | Same decision-8/9 sweep while adjacent: `font-black` h1 → `heading heading-1 heading-serif`, "Artist" eyebrow → `.eyebrow`, album count → `.meta`, `Albums` h2 → `heading heading-2`.                                                                                                  |
| `src/design-tokens.css` + `@theme` | `--shadow-2xl` added at the same soft two-layer scale (8% + 10%) — Tailwind's built-in `shadow-2xl` was still `rgb(0 0 0 / 0.5)`, leaking heavy elevation into album/artist artwork, the login card and `FullPlayer`.                                                                  |

**Verification:** `npm run lint` ✅ · `npm run check` 0/0 ✅ · `npm run test` 43 files /
541 tests ✅ · `npm run build` ✅ · built CSS audited (`--shadow-2xl: … #00000014, …
#0000001a`; fixed grid template emitted; `heading-serif` + `.eyebrow` emitted; zero
`font-black` left in `src/`).

**Open question:** decision 10's 14px body floor — `--text-sm` is still 13px and is used
for body copy in places (track titles, bios). Options: bump the token to 14px globally,
or sweep `text-sm` body usages one screen at a time. Not touched in this phase.
**→ Resolved in Phase 3e:** token bumped to 14px globally, plus the 45-site `text-xs`
classification sweep.

### Phase 3b — Search (2026-09-27)

Evidence: decision 6 (pill filter row + counts), decision 5 (section header = label +
count), decision 9 (mono metadata), decision 7 (amber reserved).

| Area                         | Change                                                                                                                                                                                                                                                                                                 |
| ---------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `Common/FilterPills.svelte`  | **New shared component** — rounded-full pills with `aria-pressed`, mono `.meta` counts, active = Surface 3 + hairline, inactive = Surface 1 + transparent border, `btn-tactile` scale. **Never amber** (decision 7). Adopted by Search here and by **Browse** in phase 3e (there is no Library route). |
| `routes/search/+page.svelte` | Result-scope filter (`all / artists / albums / tracks`) rendered as the pill row directly above the groups, only once there is something to filter; filtering to a type with no matches shows a dedicated empty state instead of blank space.                                                          |
| — same                       | Group headings (`Artists/Albums/Tracks`) were `text-sm font-semibold uppercase tracking-wider` → shared `SectionHeader` with mono counts; "Recent searches" header → `heading heading-3 heading-serif` + mono count, Clear action now neutral-with-amber-hover (no underline)                          |
| — same                       | h1 `text-2xl font-bold` → `heading heading-2 heading-serif` (matches Home); "From server/local library" note, artist album counts and album `artist · year` lines → `.meta` (12px mono, decision 9)                                                                                                    |

### Phase 3c — Player (2026-09-27)

Evidence: decision 7 (one amber action — the reference pattern puts the accent on the
primary action only), decision 8 (serif display), decision 9 (mono readouts), rejected
"glassmorphism / backdrop blur".

| Area                            | Change                                                                                                                                                                                                                                                                                  |
| ------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `Player/FullPlayer.svelte`      | **Play/Pause was white (`--color-white`) — now the amber CTA** (`var(--accent)` fill), matching album/Home/settings; foreground set to `#141210` in the Phase 3d sweep below. Audited by new test: exactly one `background: var(--accent)` button in the view.                          |
| — same                          | Track title `font-bold 22–24px` → `heading heading-2 heading-serif` (serif display, same size band); artist line → `text-base` 15px; "Now Playing" label → `.eyebrow` mono; speed readout → `.meta`; artwork radius → `--artwork-radius-hero` (16px, now with the soft `--shadow-2xl`). |
| — same                          | Toggle **states** stay amber (shuffle on, repeat on, lyrics/queue open, non-1x speed) — states, not actions, so decision 7 holds. Progress fill stays amber, matching the mini-player.                                                                                                  |
| `Player/NowPlaying.svelte`      | Both mini-player Play buttons white → amber (mobile + desktop), so the one primary action is identical across the mini bar and full player.                                                                                                                                             |
| `Landing.svelte` + `downloads/` | The last two `backdrop-blur-sm` surfaces in `src/` removed — Landing nav now opaque Surface 1 + hairline, download card kept its hairline card. Approved rejection row ("no blur surfaces") is now literally true: zero `backdrop-*` in `src/`.                                         |

### Phase 3d — Amber foreground AA sweep (2026-09-27, requester decision mid-phase)

Finding from the Phase 3c audit: `--accent` is `#e8a43a`; **white on that amber is
2.1:1** (fails decision 13's AA bar for text and icons), while `#141210` on the same
amber is **8.8:1**. `DESIGN.md` §4 had always specified a `#141210` dark icon for the
Play hero button, and `.btn-primary` in `app.css` already used dark-on-amber — the
inline-styled buttons were the stragglers. Requester chose the full sweep.

**Changed (10 sites, `background: var(--accent); color: var(--color-white)` →
`color: var(--color-surface-0)` + the `.btn-primary` inset highlight):**
`login/+page.svelte`, `album/[id]/+page.svelte` (Play), `settings/+page.svelte`
(server switch), `+error.svelte` (Try Again), `+layout.svelte` (skip link),
`NowPlaying.svelte` ×2, `FullPlayer.svelte` (Play), `EmptyState.svelte` ×2.

Already compliant (no change): `.btn-primary`, Landing logo glyph, `Artwork` hover
play glyph (`fill: var(--color-surface-0)`), all amber **fills** (progress bars, VU
bars, queue animation, cache meter) which carry no foreground. Zero white-on-amber
foregrounds remain in `src/`. `DESIGN.md` §4 Buttons now states the rule and its
contrast maths; `FullPlayer.test.ts` asserts the Play button is
`color: var(--color-surface-0)` and never `var(--color-white)`.

**Open questions from this phase** — all four taken up in Phase 3e below (decision 10's
body floor, decision 6's second `FilterPills` adoption, decision 12's motion audit,
decision 15).

**Verification (phases 3a–3d, run after the amber sweep):** `npm run lint` ✅ ·
`npm run check` 0 errors / 0 warnings ✅ · `npm run test` **44 files / 546 tests** ✅ ·
`npm run build` ✅ · `npx prettier --check` on every changed file ✅ · `graft build`
refreshed ✅ · built-CSS/HTML audit: `heading-serif`, `.eyebrow`, `.meta`, the fixed
TrackRow grid template and `--shadow-2xl: … #00000014, … #0000001a` all emitted;
zero white-on-amber pairs and zero `backdrop-blur` in `src/`; remaining
`backdrop-filter` matches in the bundle are Tailwind's unused utility definitions and
`.transition`'s transition-property list, not applied surfaces.
_(Historical: `backdrop-filter` returned to `src/` deliberately in slices 18c–18e, bounded to
overlay surfaces — ADR-0008. This paragraph describes the state after the amber sweep.)_

One run during this phase reported a suite-level `Errors 1` with 0 failed tests; every
subsequent full run exited 0 (four in total). Cause not reproduced — likely
environmental (the machine is memory-constrained).

### Phase 3e — Body floor, Browse pills, motion audit (2026-09-27, requester: "do it as well" → "All applicable")

Scope was fixed by the requester before any code moved: all four open questions, with
decision 15 recorded rather than built (its own row says "not in first pass").

**Decision 10 — 14px body floor (implemented).**

- `src/design-tokens.css`: `--text-sm` `0.8125rem` → `0.875rem`. The `:root` override in
  `design-tokens.css` was the only thing keeping Tailwind's `text-sm` at 13px. This claim
  was over-stated at first — `.btn-sm { font-size: 0.8125rem }` (9 buttons) and eight
  `text-[13px]` values in `Landing.svelte` still rendered 13px; the review round (3f)
  moved both to 14px, so the 13px tier now genuinely exists nowhere in `src/`.
- All **45** `text-xs` sites were classified against the rule _prose ≥14px · numeric
  metadata → mono `.meta` · uppercase micro-label → `.eyebrow` · row subtitles stay 12px_:
  - **→ 14px (`text-sm`)**: login HTTPS warning; settings help text ×8, both error
    alerts, the "Switch server" button and the "Active" status; search "Clear" and
    "Retry"; `SectionHeader` action label; `TrackRow` menu status ×2; toast messages.
  - **→ mono 12px (`.meta`)**: login "Beta" chip; settings "5 GB max"; downloads byte
    count; Browse genre + year counts; Home album counts ×2; `ArtistRow` album count;
    Playlists count/duration row; Sidebar version line.
  - **→ mono 11px (`.eyebrow`)**: 4 login form labels, 7 settings labels (6 section +
    1 sub-label), playlist "Tracklist", downloads "Active"/"Completed",
    Browse "Genres"/"Years" — 16 sites.
  - **Kept at 12px (metadata subtitles)**: settings username, downloads file subtitle,
    `TrackRow`/`AlbumCard`/`NowPlaying`/`QueuePanel` artist lines. `BottomNav` keeps
    `text-2xs` (11px) — the compact mobile pill label; 14px would risk overflow at
    360px, and no reference pill nav sets tab labels at body size.
- Same sweep finished **decision 8** on the screens that were still pinned to utility
  sizes: `h1` on login, settings, downloads and playlist detail became
  `.heading heading-1/2 heading-serif`, and the three `Heading`-based titles that were
  clamped to `text-2xl` (Playlists, Browse, genre) now inherit the clamp.
- `DESIGN.md` §3 rewritten: 14px `text-sm`, the 12px metadata-only floor, `.eyebrow`
  for uppercase micro-labels, and the removal of the 13px tier.

**Decision 6 — second `FilterPills` adoption, on Browse (implemented).**

- There is **no `/library` route** in this app (nav = Home, Search, Browse, Playlists,
  Downloads), so "Library's pill row" had no target; Browse is the list over 12 items
  with a genuine scope dimension (genre chips + year chips, usually dozens each).
- New scope row `All (n) / Genres (n) / Years (n)` above the chip lists, counts in mono
  `.meta`, sections conditionally rendered.
- The selected-year chip was retinted from `rgba(232,164,58,0.15)` + amber text to the
  `FilterPills` active treatment (`--color-surface-3` + hairline) — decision 7's "no
  second amber fill" applied to _filters_. Amber stays for navigation accents (Home tab
  tint, `BottomNav` active item, currently-playing row, VU bars).
- `DESIGN.md` §4 now states that split explicitly.

**Decision 12 — motion audit (audited, one gap fixed).**

- There is **no visualiser / `AudioContext`** anywhere in `src/` — the only candidate was
  `lib/utils/ambient_color.ts`, which computes colours, not animation. The only animation
  loops are the 3-bar VU indicator (runs while a track plays) and the ambient colour
  transition (runs on track change), both gated on user action.
- Gap found and fixed: the global `prefers-reduced-motion` rule zeroed durations and
  iterations but **not delays** — `.stagger-1…8` (up to 320ms `animation-delay`) would
  hold their start frame and then snap. `animation-delay` / `transition-delay` are now
  zeroed too. Skeleton shimmer and `::view-transition-*` already had their own overrides,
  and `+layout.svelte` already skips view transitions under reduced motion.
- `DESIGN.md` §6 records both halves of the audit.

**Decision 15 — pagination: not implemented.** Its own row says "not in first pass", and
result counts come from the Rust backend (`search_remote` / local FTS5), outside this
presentation-only pass. Recorded as such in `decisions.md` row 15 rather than silently
skipped.

**Verification (phase 3e):** `npm run lint` ✅ (exit 0, silent) · `npm run check` ✅
(`svelte-check found 0 errors and 0 warnings`) · `npm run test` ✅ **45 files / 552
tests** (the round run after `genres/__tests__/page.test.ts` landed; an earlier round
mid-edit showed 44/546, i.e. it predated that file) · `npx prettier --check` ✅ after
formatting the 8 files the sweep disturbed · `npm run build` ✅ · `graft build` ✅
(1209 nodes / 1809 edges / 127 cards).

### Phase 3f — review round (2026-09-28, requester: "go ahead with security check, architect and all sub agents")

A review fleet was dispatched against the uncommitted tree: security (architect,
appsec, secrets, AI-generated-code auditor), software architect, code reviewer,
frontend developer, desktop/Tauri engineer, privacy engineer, plus a build + built-CSS
audit and an evidence-based reality check. Four agents (security-architect, appsec,
architect, code-reviewer) died on provider rate limits on first launch and were
relaunched after the fix round.

**The tree holds two uncommitted workstreams** — this pass (Bucket A: tokens, CSS,
components, routes, `DESIGN.md`, `docs/**`) and a pre-existing feature pass (Bucket B:
30 Rust files, `server_id` scoping, durable offline outbox, `capabilities`, services/
stores, e2e, root docs, `opencode.json`). The brief's earlier "**Files not touched:**"
line was rewritten above to say so, and every reviewer was given the split so Bucket B
is not credited to or blamed on this pass.

**Fixed from the review findings (all Bucket A):**

| #   | Finding                                                                                                                                                                                                                                                                                            | Fix                                                                                                                                                                                                                                                                                                                                |
| --- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | Flat heading hierarchy — Home/Search `h1` were `.heading-2`, identical to `SectionHeader`'s `h2`                                                                                                                                                                                                   | Home greeting + Search title → `.heading-1`                                                                                                                                                                                                                                                                                        |
| 2   | Playlist detail rendered its name twice, the body one 36px faux-bold and outranking the `h1`                                                                                                                                                                                                       | single hero `h1 .heading-1.heading-serif`, mirroring album/artist; back-bar keeps only the link                                                                                                                                                                                                                                    |
| 3   | Playlist Play was white while album Play was amber (decision 7 split across sibling pages); Download backgrounds differed                                                                                                                                                                          | playlist Play → amber + `#141210` + inset highlight; Download → album's `rgba(255,255,255,0.08)`                                                                                                                                                                                                                                   |
| 4   | Serif sweep missed `EmptyState`, `QueuePanel` ("Up Next" was `font-bold`) and `+error` (`font-bold` display)                                                                                                                                                                                       | all three → `.heading-3/.heading-2` + `.heading-serif`                                                                                                                                                                                                                                                                             |
| 5   | The "no 13px tier" claim was false: `.btn-sm` `0.8125rem` (9 buttons) + 8 × `text-[13px]` in `Landing.svelte`                                                                                                                                                                                      | `.btn-sm` → `0.875rem`; Landing → `text-sm`; its `text-[12px]` → `text-xs`; `QueuePanel` Clear 12 → 14px                                                                                                                                                                                                                           |
| 6   | Full player could clip its transport at the 600px window minimum (fixed 20rem art, no scroll, title +6px)                                                                                                                                                                                          | content div `overflow-y-auto` + `justify-content: safe center` (via `.safe-center`); art `min(20rem, 45vh)`                                                                                                                                                                                                                        |
| 7   | Full-player seek fill/thumb were white — contradicted DESIGN.md §2 and the mini player (brief claimed "stays amber")                                                                                                                                                                               | fill + thumb → `var(--accent)` with amber glow                                                                                                                                                                                                                                                                                     |
| 8   | NowPlaying desktop time/volume group `w-1/4` (136px) held ~182px of content                                                                                                                                                                                                                        | `shrink-0` content-sized; left column unchanged                                                                                                                                                                                                                                                                                    |
| 9   | Home artist tiles hard-coded `rgba(255,255,255,0.06/0.12)` + `rounded-2xl` while `AlbumCard` used the phase-1 tokens                                                                                                                                                                               | → `--album-card-radius` / `-border` / `-border-hover`                                                                                                                                                                                                                                                                              |
| 10  | Browse chips sat one surface step above `FilterPills` on the same screen                                                                                                                                                                                                                           | genre/year chips → `--color-surface-1` + transparent hairline (active = surface-3 + hairline)                                                                                                                                                                                                                                      |
| 11  | `Landing` still used `hover-lift` (rejected pattern) and sans `heading-1` section intros                                                                                                                                                                                                           | lift removed **and** the `.hover-lift` utility deleted (zero callers); both `h2`s → `.heading-serif`; card radius → card token                                                                                                                                                                                                     |
| 12  | `.eyebrow` (weight 500) and `font-medium` `.meta` rendered synthetic — JetBrains Mono loaded 400-only                                                                                                                                                                                              | import now `wght@400;500`                                                                                                                                                                                                                                                                                                          |
| 13  | `FilterPills` `onchange: (id: string)` forced `as SomeUnion` casts at both call sites                                                                                                                                                                                                              | component made generic (`generics="T extends string"`); both casts deleted (search needed a `type Filter` annotation so `T` doesn't widen — caught by `npm run check`)                                                                                                                                                             |
| 14  | `SectionHeader` count was `aria-hidden` (Home/artist counts sighted-only) and its action button defaulted to `type="submit"`                                                                                                                                                                       | count exposed; `type="button"` added                                                                                                                                                                                                                                                                                               |
| 15  | `BottomNav` label wrapped at ≤320px; `justify-around` was dead (all children `flex-1`)                                                                                                                                                                                                             | `whitespace-nowrap`; dead class removed                                                                                                                                                                                                                                                                                            |
| 16  | `Sidebar` version line wrapped after the `.meta` move (29 chars mono ≈ 230px in a 200px box)                                                                                                                                                                                                       | `truncate`                                                                                                                                                                                                                                                                                                                         |
| 17  | `+layout` reserved 88px of mobile bottom padding on pages with no dock (login, signed-out landing)                                                                                                                                                                                                 | padding gated on `auth.isAuthenticated && !isLoginPage`                                                                                                                                                                                                                                                                            |
| 18  | `selectYear` had no stale-response guard (A→B click could show A's albums)                                                                                                                                                                                                                         | generation token discards stale responses; `scopeOptions` → `$derived`                                                                                                                                                                                                                                                             |
| 19  | Dead tokens introduced by phase 1 — `--focus-ring` (no consumer; inline button shadows would override a shadow ring anyway), `--meta-text*`                                                                                                                                                        | deleted; focus documented as the `:focus-visible` outline rule instead                                                                                                                                                                                                                                                             |
| 20  | Redundant inline `color: var(--text-tertiary)` under `.eyebrow` (which already sets it) — settings ×6, genres ×2                                                                                                                                                                                   | removed                                                                                                                                                                                                                                                                                                                            |
| 21  | Docs drift: `240ms` stagger ceiling (real: `320ms`), decision-5 adoption claim ("Library, Playlist" don't exist), brand-guidelines "rows 13–14px", "`--focus-ring` token", "preconnected" (no `<link rel=preconnect>` exists), `decisions.md` row 7/10/13 wording                                  | all corrected; DESIGN.md §3 gained a heading-hierarchy rule and an honest font-loading note                                                                                                                                                                                                                                        |
| 22  | `docs/design-references/README.md` carried `/var/home/<user>/…` paths                                                                                                                                                                                                                              | rewritten to `~/tmp/opencode/…`                                                                                                                                                                                                                                                                                                    |
| 23  | `--button-primary-text` was still `var(--color-white)` over an amber background (unused, but a white-on-amber pair waiting to be picked up)                                                                                                                                                        | → `var(--color-surface-0)`; `::selection` measured instead of "fixed" (≈10:1 composited)                                                                                                                                                                                                                                           |
| 24  | appsec **F2 (Medium)** — `artist.image_url` from `get_artist_info` flowed straight into `<img src>`; the Rust layer passes the server's URL through unvalidated (its sibling `bio` _is_ stripped), and login explicitly supports plain-HTTP servers, so an on-path or hostile server picks the URL | sink-side allowlist `safeRemoteImage()` in `artist/[id]/+page.svelte`: `http(s):` / `cover:` / same-origin path only, anything else falls back to the default artwork. The matching `scheme()` filter in `src-tauri/src/commands/search.rs:137-141` is recommended to the owner of that file (Bucket B — not touched by this pass) |
| 25  | appsec **F4** — `decodeURIComponent($page.params.name)` double-decodes (SvelteKit already decodes route params) and throws `URIError` on a genre containing a literal `%`, dropping the page to the error boundary                                                                                 | defensive `try/catch` returning the raw param                                                                                                                                                                                                                                                                                      |
| 26  | appsec test gaps — genre chip href encoding, `FilterPills` `type="button"`, the new stale-year guard and the amber seek fill had no assertions                                                                                                                                                     | 4 new tests (`genres` ×2, `FilterPills` ×1, `FullPlayer` ×1)                                                                                                                                                                                                                                                                       |
| 27  | switching years left the previous year's grid visible under the new selection until the response landed                                                                                                                                                                                            | `yearAlbums = null` reset at the start of `selectYear`                                                                                                                                                                                                                                                                             |
| 28  | **architect F2** — the amber CTA triple was copy-pasted inline into 11 call sites; `.btn-primary` hardcoded `#141210` while every copy used `var(--color-surface-0)`, and `login` + `+error` were `rounded-lg` against §4's "full pill"                                                            | `.btn-primary` now reads `--button-primary-bg`/`--button-primary-text`; all 11 copies attach the class (geometry stays local); `login`/`+error` made pill; FullPlayer's `shadow-lg` dropped (a utility layer would have beaten the components-layer inset highlight and changed the button's face)                                 |
| 29  | **architect F3** — four raw amber-tint alphas inline (Home tabs 0.12 + hairline, current row 0.08) and Browse chips resting at `--text-primary` while `FilterPills` rests at `--text-secondary`                                                                                                    | `--accent-tint` / `--accent-tint-border` / `--accent-tint-quiet` tokens with a ramp comment; chips → `--text-secondary`; §4 gained the one-line discriminator (amber tint = view/route selection + current item; surface step = subset selection)                                                                                  |
| 30  | **architect F4** — TrackRow's grid literal duplicated in the album header row, and `3.5rem`/`4.5rem` sat 1–2px off the widest `.meta` duration and the three action icons                                                                                                                          | `.track-row-grid` utility (`3.75rem`/`4.75rem` with headroom) consumed by both rows, so alignment and overflow move together                                                                                                                                                                                                       |
| 31  | **architect F4b** — TrackRow's inline `background` beat its own `hover:bg-white/[0.04]`, so non-current rows never highlighted; raw `white/[0.04]` instead of the existing `--track-row-bg-hover`                                                                                                  | `.track-current` class in the utilities layer (still beats the hover tint on the current row) + `hover/focus:bg-[var(--track-row-bg-hover)]` everywhere else                                                                                                                                                                       |
| 32  | **architect F5** — `Sidebar`'s brand was a second `h1` on every desktop page, `font-bold` on Instrument Serif (400 only = synthetic weight §3 bans)                                                                                                                                                | `<span>`, weight 400 — §3's "one `h1` per page" is now literally true                                                                                                                                                                                                                                                              |
| 33  | **architect F5b + code-review #4** — §3 documented the classes but not `<Heading>` vs raw markup, the `.eyebrow` `h2` tier, `.display` ≠ `--font-display`, or Landing's larger scale                                                                                                               | all four documented (§3 "the classes are the API"; Landing recorded as the deliberate exception)                                                                                                                                                                                                                                   |
| 34  | **code-review #2** — the arbitrary-value `justify-content: safe center` class drops _silently_ (whole declaration, → top-alignment) on WebKit < 17.6                                                                                                                                               | `.safe-center` utility: plain `center`, upgraded under `@supports (justify-content: safe center)`                                                                                                                                                                                                                                  |
| 35  | **code-review #1** — Home's "Favorite Songs" exposes its count beside 5 rows with no affordance (the other four shelves have "See All")                                                                                                                                                            | `action="See All"` → starred tab                                                                                                                                                                                                                                                                                                   |
| 36  | **code-review #3** — Landing's final CTA was `.display` half-overridden by an inline `font-size`, inheriting the hero's `0.95` line-height at a smaller clamp                                                                                                                                      | `.display-sm` utility                                                                                                                                                                                                                                                                                                              |
| 37  | **code-review #7** — `text-[14px]` ×2 where `text-sm` is exactly `0.875rem`                                                                                                                                                                                                                        | → `text-sm`. `text-[16px]` kept deliberately: `--text-base` is **15px** here, so no utility equals it                                                                                                                                                                                                                              |
| 38  | **architect F7** — playlist hero art never picked up decision 3's `--artwork-radius-hero` (`rounded-xl shadow-xl` vs album's hero); `#dc2626` literal where `--error-hover` exists                                                                                                                 | → `rounded-[var(--artwork-radius-hero)] shadow-2xl`; → `var(--error-hover)`                                                                                                                                                                                                                                                        |
| 39  | **security-architect nit** — Browse year/genre chips carry no `role="group"` although `FilterPills` does                                                                                                                                                                                           | `role="group"` + `aria-label` on both rows                                                                                                                                                                                                                                                                                         |
| 40  | **code-review #5/#6** — the FilterPills generics annotation requirement lived only at one call site; the seek-fill test's query could have matched the amber thumb                                                                                                                                 | comment above `generics="T extends string"`; the test is scoped to the slider, asserts fill _and_ thumb, and now checks the `.btn-primary`/token contract against `app.css` + `design-tokens.css` (the amber triple no longer lives in an inline style)                                                                            |

### §11 rows 41–51 — mobile / Android-WebView polish pass (viewport, safe-area, touch targets)

Static CSS-arithmetic audit at 390×844 (portrait) and 844×390 (landscape). Every size below
is _derived_ from the declared padding / icon / line-height values of the file cited in its
own cell — no browser run and no `test`/`build`/`lint`/`check` in this pass, so the numbers
are arithmetic, not measurement. Rows 41–51.

| #   | Finding (measured at 390×844)                                                                                                                                                                                                                                                                                                                                                                                                                    | Fix                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 41  | iOS-style notches: no `viewport-fit=cover`, so every `env(safe-area-inset-*)` stays inert (WebView reports `0px` without `cover`).                                                                                                                                                                                                                                                                                                               | `src/app.html` viewport meta → `width=device-width, initial-scale=1, viewport-fit=cover`. Cite: MDN _viewport-fit_.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| 42  | `env()` with no fallback → an Android WebView that ignores it yields an invalid `calc()` and silently drops the whole offset.                                                                                                                                                                                                                                                                                                                    | Every offset is `calc(<base> + env(x, 0px))` **and** keeps its class-level fallback (`bottom-3` / `left-3` / `right-3` …): if `calc()` computes invalid the declaration falls back to `bottom: .75rem` rather than dropping. Cite: MDN _env()_ custom fallback.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| 43  | Side insets: notch / round-corner padding applied only at the bottom edge.                                                                                                                                                                                                                                                                                                                                                                       | `BottomNav.svelte` adds `left`/`right: calc(.75rem + env(safe-area-inset-*, 0px))`. Portrait-first, so only wide (landscape) devices see it.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| 44  | Inset propagation: bottom nav and sheet use `env()` while the surfaces stacked above them did not, so on a notched device the nav eats the last 34px of `main`'s reserve.                                                                                                                                                                                                                                                                        | `+layout.svelte` `main` mobile `padding-bottom` → `calc(11rem + env(safe-area-inset-bottom, 0px))` (track playing) / `calc(5.5rem + env(…))` (idle); `NowPlaying.svelte` mobile `bottom` → `calc(5.5rem + env(…))`; `FullPlayer.svelte` sheet header → `padding: env(top) env(right) 0 env(left)`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| 45  | WebView hygiene: default **grey/blue** tap highlight, `overscroll-behavior: auto` (chained gesture scrolls the page / pull-to-refresh yanks the app), Android font-boosting + iOS text inflation reflowing the fixed type scale.                                                                                                                                                                                                                 | `app.css` html rule: `overscroll-behavior: none`, `-webkit-tap-highlight-color: var(--accent-tint)`, `-webkit-text-size-adjust: 100%` (+ unprefixed); `@layer base` `touch-action: manipulation` on `a/button/input/select/textarea/summary/label/[role=…]` (kills the 300 ms double-tap-zoom delay) — **except** the seek sliders, which keep their inline `touch-action: none` (inline beats the layer) so drag-to-seek is untouched; `+layout.svelte` `main` → `overscroll-none`. Cites: MDN _overscroll-behavior_, _touch-action_, _-webkit-tap-highlight-color_, _text-size-adjust_.                                                                                                                                                                                                                                                                                                       |
| 46  | Touch-target floor: no systemic 44px guarantee — `.btn` base is **42px** (10px padding + 20px line + 2px border), `.btn-sm` **34px**, `.btn-lg` 46px; two dozen controls measured 14–42px before the pass (WCAG 2.5.5 AAA, 2.5.8 AA).                                                                                                                                                                                                            | `app.css` adds the `.touch-44` overlay: `::after { content:""; position:absolute; left/top:50%; transform:translate(-50%,-50%); width/height: max(100%, 2.75rem); border-radius: inherit }` (44px, `max()` keeps anything already ≥44 untouched). Attached to `.btn` implicitly (`.btn { position: relative }` + `.btn::after`, so **every** `btn`/`btn-sm`/`btn-lg`/`btn-ghost` inherits it) and opt-in elsewhere (`class="touch-44"`). **Real boxes** (`min-h-11 min-w-11`) instead, where an overlay would be clipped by `overflow-*` or overlap a neighbour: settings `Switch` + confirm `×`, `QueuePanel` Clear, home tabs strip (`overflow-x-auto`). Separately, `StarButton` takes a `class` prop defaulting to `touch-44` (the halo), while `AlbumCard` passes `class=""` — the hover-gated star sits _inside_ the card link, where a 44px halo would steal the card's own corner taps. |
| 47  | `TrackRow` action cluster `gap-1` (4px) cannot clear the star's 13px `::after` overhang — it landed 9px on top of the playlist button.                                                                                                                                                                                                                                                                                                           | `gap-1 → gap-3` (not `gap-2`). The star's halo is `max(100%, 44px)` over an 18px box, i.e. 13px of reach each side: a 4px gap left 9px of overlap, 8px still left 5px sitting on the playlist button, 12px clears it (1px). The extra 8px is free — the cluster is `justify-end` inside the fixed `4.75rem` action column, so it overflows _left_ into the 16px grid gap (1.2px → 9.2px, still 6.8px clear of the duration column), and the title column does not move.                                                                                                                                                                                                                                                                                                                                                                                                                         |
| 48  | Sub-44 inline and text targets (measured box → 44px hit): `SectionHeader` action `See All` + arrow (20px tall), `FilterPills` chips (42px), `EmptyState` CTAs (40px), `ToastContainer` `✕` (22×15px), search `Clear` / `Retry` (20px), recent-search pills (38px) and their `✕` (20px), genre chips (36px), album/artist/genres back links (20px), `Landing` footer links (20px) and its `sm:`-only nav links (20px), sync-bar `Dismiss` (20px). | `touch-44` on each. None is clipped (no `overflow-*` ancestor) and none reaches a neighbour: `FilterPills` 42 → 44 grows 1px against `gap-2`; `EmptyState` 40 → 44 grows 2px against `gap-3`; the toast `✕` stays inside the toast's `p-4`. The track-chooser menu is the exception — it is `overflow-y-auto`, so a halo would be cut at the first/last row: its items went `py-2 → py-3` (36 → 44px real box) instead.                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| 49  | Icon-only controls, box → hit area: FullPlayer header `close` (desktop branch only), `lyrics`/`queue` 36px; transport `shuffle`/`repeat` 22px, `prev`/`next` 30px, speed pill ≈30×22px, play 68px; NowPlaying `prev`/`next` 34px, `play` 40px; playlist hero `Play`/`Download`/`Rename`/`Delete` 44px (`p-3` + 20px icon); album hero `Play`/`Shuffle` 40px, `Download` 28px, star 18px.                                                         | `touch-44` on each, then every adjacent pair re-summed by hand: FullPlayer header `gap-1 → gap-2` (4 + 4 = 8 — the two halos meet exactly instead of overlapping); NowPlaying transport `gap-2` (5 + 2 = 7 < 8); FullPlayer transport `gap: 2rem` (11 + 7 = 18 < 32) — the 68px play button needs no growth because `max()` leaves anything ≥44 alone; star + speed row `gap-6` (13 + 7 = 20 < 24); playlist hero `gap-3` with 44px boxes (halo = box, no growth). Two pairs still contest a few pixels — see the reported list below.                                                                                                                                                                                                                                                                                                                                                          |
| 50  | Inputs and `<select>`s — a pseudo-element never renders on a replaced element, so the halo cannot help: login fields `py-2.5` (42px) and `httpConfirm` (40px), settings `select`s `py-2` (36px), playlist create + rename inputs `py-2` (36px); search input already 46px; settings checkboxes `h-4 w-4` (16px).                                                                                                                                 | `py-3` on all nine → 46px (login's three fields + `httpConfirm`, settings' three `select`s, playlist create + rename). The checkboxes keep `h-4 w-4`: each is wrapped by a full-width, ≥44px-tall `<label>` — the label _is_ the target, and growing the box would break the row rhythm. The settings `Switch` (32px) and its `×` (26px) are real `min-h-11` / `min-h-11 min-w-11` boxes rather than halos: they sit 8px apart in one cluster, and a 44px halo on the `×` would reach 9px left, onto the Switch pill.                                                                                                                                                                                                                                                                                                                                                                           |
| 51  | Top safe-area: `viewport-fit=cover` draws the WebView _under_ the status bar / cutout, but only the sheet header and the bottom offsets had been compensated — the scroller, both sticky headers, the toast stack and the sync bar were still pinned to `y=0` and would sit behind the status-bar icons.                                                                                                                                         | `app.css` gains `#main-content { padding-top: env(safe-area-inset-top, 0px) }` (`0px` on any window without an inset, so desktop does not move); `top: env(safe-area-inset-top, 0px)` inline on Home's `sticky top-0` shelf header and Landing's nav — a sticky child sticks to the _scrollport_ edge, above the scroller's padding box, so it cannot inherit it; `ToastContainer` → `top/right: calc(1rem + env(…, 0px))` and `SyncProgressBar` → `top/left/right: env(…, 0px)`. Every one keeps its class-level `top-4` / `top-0` / `left-0` / `right-0` fallback for the invalid-`calc()` case (row 42).                                                                                                                                                                                                                                                                                     |

**Reported, not fixed (pre-existing, out of this pass's scope):**

- **Mobile FullPlayer has no dismiss.** The 40×4 drag handle is decorative, `onClose` fires on
  Escape only, and there is no tap/drag-out gesture — an Android user exits via system Back
  (WebView) or not at all (Tauri). Needs a swipe-down/Back gesture or a real close control.
- **Playlist detail's track list is broken at 390px (pre-existing).** The page is `p-6`
  (24px each side) and every row sits in a `flex items-stretch gap-2` next to three 32px
  reorder buttons, so the row gets 390 − 48 − 96 − 24 = **222px**. `.track-row-grid`
  (`2rem minmax(0,1fr) 3.75rem 4.75rem`, `gap: 1rem`) needs 32 + 60 + 76.8 + 48 = 216.8px
  of fixed tracks _plus_ the row's own `px-4` (32) = **248.8px** → the `minmax(0,1fr)`
  title column resolves to **0** and the fixed tracks overflow right by 26.8px, underneath
  the reorder buttons. The fix is a mobile grid variant or hiding the reorder column below
  `sm` — both rewrite the contract-pinned `.track-row-grid` literal, so not taken here.
  The same grid on the album/artist pages has no reorder column but does have `px-8`, so
  there the title cell is 77px and the title/artist text gets ~29px (36px artwork + 12px
  gap are subtracted) — heavy truncation rather than a collapse.
- `opacity-0` hover-gated buttons (TrackRow queue/playlist, downloads play/delete,
  QueuePanel reorder/remove) remain **tappable** on touch — invisible targets. Fix = show on
  `:active`/`:focus-visible` too, which is a behaviour change.
- `input[type=search]`'s native cancel button is hidden by `app.css` with no custom clear
  control, so clearing relies on the keyboard's Del key.
- **Two halo pairs still contest a few pixels — measured, then accepted.** (a) Album hero:
  `Download` (28px box → 8px reach) beside the star (18px box → 13px reach) in a `gap-4`
  row = a 5px band where the star wins (later positioned sibling). Exclusive reach stays
  31px and 39px, both above the 24px AA floor. Not widened: `gap-6` needs 21px of room and
  Play + Shuffle + Download + star already fill ~315 of the 326px the `px-8` hero has at
  390px, so `gap-5` alone would overflow. (b) Playlist reorder cluster: three 32px boxes
  (`p-2` + 16px icon) at `gap-2` = a 4px contested band → 34px exclusive each (≥24 AA).
  Widening it subtracts from the TrackRow column directly (12px at `gap-3`, 36px at
  `gap-5`) and would deepen the 390px grid bug above, so the gap stays.
- **Pointer-branch leftovers (never rendered by the Android WebView).** NowPlaying's
  desktop mini-player prev/next are 16×16 icon-only at `gap-5` — under 24px, but WCAG
  2.5.8's _spacing_ exception holds (centre-to-centre 36px, so no 24px circles intersect)
  and the hover-revealed volume slider is `h-1` (4px) with a native thumb. `Sidebar`'s nav
  is gated on `!isMobile`, and `h-screen` / `min-h-screen` stay: a plain WebView has no
  collapsing URL bar, so `vh` ≈ `dvh` here.
- **The seek sliders stay at a 20px band** (`py-2 -my-2` + inline `touch-action: none`
  with pointer capture): the 2.5.8 spacing exception applies (the nearest interactive
  target is a transport button 20px+ away) and a native drag is the essential interaction
  for scrubbing — a bigger box would only invite accidental seeks.
- **`isMobile` stays a one-shot UA/width check.** Adding a width listener would flip
  `main`'s padding, the nav dock and the whole player layout mid-rotation.

**Reported but not fixed here** (all Bucket B / pre-existing / repo policy — owner
decision needed):

- **Three reviewers independently: the commit boundary is the real risk (appsec F1,\n architect F1, security-architect M1, code-review #8).** The tree's edits are interleaved\n _by hunk_, not by path — and Bucket A also is not self-contained:\n - **A cannot compile without B.** 12 Bucket A files import Bucket B modules/symbols that\n don't exist at HEAD (`StarButton` → `star-queue`, `FullPlayer`/`+layout`/`settings` →\n `capabilities`, `+layout`/`settings`/`playlist` → `offline-outbox`, `TrackRow` →\n `addTrackToPlaylist() → boolean` (a `void` return at HEAD, so `const applied = await…`\n is a hard TS error against HEAD), plus `getAlbumById`/`getArtistInfo`/\n `getAlbumListRemote`/`refreshStarred`/`reorderPlaylist`/`searchLibrary`'s new shape).\n A path-scoped commit of A alone fails `svelte-check`/`build`.\n - **Two paths belong to neither declared list.** `src/lib/utils/format.ts` (+ its test) is\n a _Bucket A_ feature (`formatAlbumDate`, consumed by `AlbumCard`) — widen A's path list\n to include it. `docs/app-flow.html` describes Bucket B behaviour (`getStarred2`) —\n assign it to B or call it out as unassigned.\n - **Bucket A's own additions are untracked, so `git diff` won't show them**: `src/lib/views/`,\n `FilterPills.svelte`, `SectionHeader.svelte` and the three new test dirs must be staged\n explicitly or the pass lands without its own components.\n - **Also inside A's paths, but not A's work:** functional hunks in `StarButton.svelte`,\n `+layout.svelte` (`isPublicPage` exempting `/` from the unauthenticated redirect,\n startup `flushScrobbles`/`flushOfflineMutations`, `capabilities.load()`),\n `settings` (clear/flush/wipe IPC), `playlist/[id]` (reorder + snapshot registry),\n `+page.svelte` (two new remote album-list fetches), `search` (contract change),\n `FullPlayer` (lyrics gated on `capabilities`). Commit presentation hunks and feature\n hunks separately, and get the `/` public-route exemption an explicit sign-off from\n whoever owns routing (verified non-leaking: every data load on `/` is gated on\n `auth.isAuthenticated`, and the signed-out branch renders only the static landing page).
- appsec **F3** — `canEdit` in `playlist/[id]/+page.svelte` fails _open_ when the owner is
  unknown (`return true`); fine only if Navidrome enforces ownership server-side (the
  offline queue can replay a rejected mutation later).
- appsec test gaps belonging to the other workstream: `FullPlayer`'s new
  `capabilities.supportsLyrics` gate has no two-state test (the store returns `true` while
  unprobed, so a stuck gate passes the suite), and `settings/page.test.ts` doesn't mock
  `offline-outbox`, so any future test that clicks "remove server" or "wipe" will throw.
- informational: search's nested `role="status"` double-announces the offline banner;
  pre-existing (HEAD) FullPlayer document-level Tab trap and `<button>` wrapping
  `NowPlaying` in `+layout.svelte`.
- privacy **MEDIUM-1** — artist-image URLs fetched from third-party origins with no origin
  check while `PRIVACY.md` promises server-only egress (two independent findings). Note the
  appsec sink guard in row 24 validates _schemes_ only; it does not restrict _origins_, so
  this privacy item stays open. Security-architect L5 suggests same-host-only or rewriting
  through the `cover://` proxy — but Navidrome's artist images normally _are_ third-party
  (last.fm), so that trade-off is product, not security: owner decision.
- Google Fonts `@import` blocked by the Tauri CSP so desktop likely falls back
  to system faces while `PRIVACY.md`/`brand-guidelines` implied otherwise (now documented
  in DESIGN.md §3 — self-hosting the 3 WOFF2 files is the real fix); no secret-scanning
  gate (pre-commit + CI recommended); `.idea/ .claude/ .prompts/` not gitignored;
  `opencode.json` plugin removal + blanket `bash: allow`; `CONTEXT.md` describing code that
  does not exist (other workstream); startup IPC flushes on the cold-start path —
  specifically `+layout.svelte`'s `void flushScrobbles()` runs without the auth gate its
  sibling outbox effect has (harmless today: Rust `flush_scrobbles` requires an active auth
  and rows are `server_id`-scoped, so no cross-server replay — but gate it for symmetry);
  `server_id` storing `serverUrl::username` in plaintext (HMAC option noted);
  `console.error` in the new outbox queues bypassing `sanitizeErrorMessage`;
  `isMobile` computed once at mount, so the bottom pill is browser/mobile-only by design
  (correct per DESIGN.md §5, but worth saying out loud).

**Verification (phase 3f):** `npx prettier --write/--check` ✅ (23 paths, then 6 files for
the appsec increment — no reflow needed either time) · `npm run lint` ✅ · `npm run check` ✅
0/0 (after the `type Filter` fix) · `npm run test` ✅ **45 files / 556 tests** (552 + the 4
appsec-gap tests) · `npm run build` ✅ · `graft build` ✅ · built-CSS audit ✅ — `.btn-sm` emits
`.875rem`, **zero** `.8125rem` anywhere in `build/`, `--focus-ring` and `.hover-lift`
absent, `--button-primary-text: var(--color-surface-0)` present, `justify-content:safe
center` emitted, `JetBrains Mono wght@400;500` in the import. (The only `13px` left in the
bundle is a dead `.text-[13px]` utility Tailwind generates because these docs _mention_
the string; no markup uses it.)

### §11 "Reported, not fixed" — resolution addendum (slice 12, 2026-10-15)

Every item in the _Reported, not fixed_ list above is now closed; the record stays
untouched for provenance, with resolutions here:

- **Playlist row collapse → fixed, and generalized.** The suggested "mobile grid variant"
  shipped as a shared one: `app.css` media-scopes the 3-column template onto the **base**
  `.track-row-grid` (so the album header and the rows move together — the pinned desktop
  literal is untouched, just no longer the _only_ rule), Duration drops into the
  subtitle, and the album header's Time + spacer cells hide via `.track-row-time` (no
  phantom second row). The playlist's 3-button cluster hides below `md` and folds
  Move up / Move down / Remove into the row's ⋯ menu (`TrackRow`'s `menuActions`
  snippet); below `md` the ⋯ is the persistent cluster on _every_ pointer type, which
  also removes the old fine-pointer dead end. The `px-8`/`~29px` truncation this section
  measured for album/artist/search rows is fixed by the same rule (their pages have no
  side cluster, so they get the full width). Probed at 390×844 with Playwright:
  header/rows both `24px 178px 76px`, `titleWidth 94` (was ~29–34), cluster `display:none`,
  ⋯ `display:flex`, subtitles `· 5:12` — evidence in `evidence/screenshots/*-rowgrid-fixed.png`
  and pinned by `TrackRow.test.ts` ("mobile row grid (P0-7 generalized)").
- **`input[type=search]` clear → fixed.** `Clear query` swaps into the palette chip's slot
  while a query is typed, empties the field and refocuses it (named distinctly from the
  no-results empty-state's "Clear search" CTA so both controls never share an accessible
  name).
- **`opacity-0` on touch → already fixed before this slice (stale entry).** TrackRow's
  clusters are `display`-gated per pointer capability (P0-8), and downloads/QueuePanel
  carry `[@media(hover:none)]:opacity-100`.
- **Mobile FullPlayer dismiss → already fixed before this slice (stale entry).** The
  chevron-down close button renders unconditionally, the header drags to dismiss, and
  Escape still works.
- **Halo contests / pointer-branch leftovers / seek bands → accepted as documented**
  (unchanged; the reorder-cluster note that said widening the gap "would deepen the 390px
  grid bug" no longer applies — the cluster is hidden below `md` now, but the halo math
  at `≥md` is unchanged and still passes).

---

## 12. Direction v2 — the app-reference set (2026-10-15)

v1 grounded the app in **web component galleries** and produced the shell that ships: warm
charcoal, hairline cards, soft elevation, serif display type, mono metadata, the floating pill.
It could not speak to the now-playing experience, because none of the ten sites was a music
player. Set B is five that are (`sites.md`), and this section is what it changed. Each item is
either **Shipped** (in `src/` with a test that fails if it stops being true) or **Specified**
(decided in `DESIGN.md` §9, lands as its own slice — never as a silent restyle).

### 12.1 Shipped

1. **The player is a stage, not a card.** The now-playing surface carries a full-bleed ambient
   wash of the cover — `blur(80px) saturate(150%) brightness(45%)` at 70 % opacity, ellipse-bounded
   so the tint cannot reach the text band — with the artwork as the only colour on the chrome.
   _Status: **Shipped** (slice 18e). Tests: `ambient-contrast.test.ts`, `glass-surfaces.spec.ts`._

2. **Glass is an overlay material with a measured envelope, and it is on by default.** Fill
   `--color-surface-1` at alpha **0.82**, `blur(20px)`, `saturate(180%)`, both prefixed and
   unprefixed, opaque `@supports` fallback, allow-list of overlay surfaces only (now-playing bar,
   ambient backdrop + full player, queue sheet, dialogs + scrims, toasts — the dock is explicitly
   off it), with a "Reduce transparency" opt-out that defaults to off.
   _Status: **Shipped** (18c–18e, [ADR-0008](../../adr/0008-bounded-glassmorphism.md)). Ratchet:
   `T28` in `design-enforcement.test.ts` allows `backdrop-filter` in exactly one file._

3. **Contrast is guaranteed by the scrim, not by the fill.** The bottom scrim returns to solid
   `--bg` from the edge to **50 % of the viewport** and fades out by 60 %, so text sits on the
   canvas and keeps its audited ratios. Measured, not asserted: a pure-white cover is the worst
   case, and **removing the scrim makes secondary and muted text fail**.
   _Status: **Shipped** (18e). Apple's third axis — `prefers-contrast: more` forcing an opaque
   fill with a defined edge — also lands here._

4. **Speed is measured.** "Opens fast, scrolls large libraries smoothly" stopped being an
   adjective: `npm run eval` measures seed cost, store size, a 50k-track albums page, an artists
   page and FTS search against a committed baseline, and fails a run that regresses past its
   threshold. _Status: **Shipped** (slice 17). `docs/eval.md` declares the metrics that are not yet
   implemented, and the slice that makes each meaningful._

### 12.2 Specified in `DESIGN.md` §9 — not built

5. **Vinyl motion vocabulary.** Named tokens `spin-fast` / `spin-slow` / `wobble`, mirroring the
   _shape_ of MD Vinyl's rotation state machine (speed variants plus an eccentric variant, easing
   in named resources), implemented in CSS, inheriting the `prefers-reduced-motion` rule and the
   `full`/`simplified` preference. **One metaphor, restraint elsewhere** — a second animation must
   justify itself. Exact durations are ours; the reference's values are not read out or copied.

6. **Accent system.** Six presets + picker + hex, with the **foreground derived and
   contrast-checked** rather than hard-coded — amber stays the default. ADR-0007's consequence is
   binding: the contrast ratchet is re-run for **every** palette the picker can produce, and the
   token set is ratcheted (the orphan-token rule applies to any accent token).

7. **Configurable surfaces.** Pin/hide Home rows and choose the player's buttons, with
   **opinionated defaults that ship** and configuration that does not become a settings wall —
   the AmpSonic pattern.

8. **Android widget.** 2–3 sizes (small: art + play; medium: art + transport + title; large:
   - queue) drawn from the token set against **one accent**, never MD Vinyl's five hard-coded
     theme colourways, and never a per-size locked-state upsell layout.

9. **Copy honesty.** A quality badge stating what is actually playing (including when the server
   transcoded), and a "state the limit" rule for platform caveats. **A live case exists already:**
   the engine cannot decode Opus, so a `format=opus` transcode must not be offered — recorded in
   ADR-0005's amendment rather than implied away.

10. **The audio settings surface** (the credibility bar set B set): gapless; crossfade 1–12 s
    equal-power with the album exception and no crossfade on skips or radio; ReplayGain
    track/album + preamp + clip prevention read from the server; a 10-band EQ 31 Hz–16 kHz ±12 dB
    with a draggable curve and named presets; a per-network quality ladder.
    _Status: the rules are **built** (`audio/dsp.rs`, 19a) and so is the decoder (19b); the
    source/ring buffer, output, resample and the controller are **19c–19f** behind the unchanged
    `AudioController` seam._

### 12.3 What v2 deliberately does **not** do

- **No re-anchor of rows 1–15.** The set-A decisions still ship and their measurements still hold;
  v2 adds, it does not relitigate.
- **No new palette, and no light mode.** Set B is native iOS/Android; Resonance keeps the warm
  charcoal ladder and the audited contrast rules (`DESIGN.md` §2/§4).
- **No 3D, no WebGL stage, no skeuomorphic rebuild.** The metaphor grows through surface, motion
  and tokens — not a renderer.
- **No reference assets, copy, or code.** Clean-room throughout: patterns, proportions and counts
  only. Set B's own guardrail file records that MD Vinyl's drawables, layouts, strings and code are
  never extracted, committed or shipped.
