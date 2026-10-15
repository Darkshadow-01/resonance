# Design Reference Evidence Package

Evidence gathered to ground the Resonance UI in observed reality instead of taste.
**This folder holds two evidence sets, and only the second one is the current canon.**

| Set                                     | When       | What was studied                                                      | Method                                        | Status                                                                       |
| --------------------------------------- | ---------- | --------------------------------------------------------------------- | --------------------------------------------- | ---------------------------------------------------------------------------- |
| **A — web-gallery crawl**               | 2026-09    | 10 design/component galleries (curated, 21st.dev, threeui, amicro, …) | Playwright census at scale: computed styles   | **Archived measurement.** Still the evidence behind `decisions.md` rows 1–15 |
| **B — app-reference recon (the canon)** | 2026-10-15 | NaviBeat, AmpSonic, MD Vinyl (iOS + Android APK), Apple Music Web     | Clean-room recon of public sources + APK read | **Current canon.** ADR-0007, ADR-0008 and `DESIGN.md` v3 rest on this set    |

Set A is not deleted and is not wrong — it measured real UIs and produced 15 decisions the
shipped app still follows. It became the wrong _compass_ for one specific question: it was
a sample of **web component galleries**, and the brief is to build a **music player**, so it
could say nothing about the now-playing stage, widgets, vinyl motion, or whether a player
chrome should carry blur. The transparent record of that is in
[`decisions.md`](decisions.md) — its glassmorphism row is marked **superseded**, not removed,
and the paragraph sits next to the decision that replaced it.

## Contents

| Path                           | What it is                                                                                                             |
| ------------------------------ | ---------------------------------------------------------------------------------------------------------------------- |
| `sites.md`                     | **Set B**, reference by reference: sources, what each contributes, what it cannot tell us, limitations                 |
| `extracted/<reference>.md`     | **Set B**, per-reference extraction (11-part template): palette, type, shape, layout, components, motion, a11y, borrow |
| `decisions.md`                 | The decision table — rows 1–15 (set A evidence, still live) then rows 16+ (set B evidence)                             |
| `design-brief.md`              | The brief for the Resonance UI change: v1 direction (executed) + §12 v2 direction (the set-B delta)                    |
| `extracted/web-galleries/*.md` | **Set A**, archived: the ten 2026-09 extractions, kept as the measured record                                          |

Raw material for set A (51 MB of screenshots, computed-style audits, a11y probes) lives
outside the repo in `~/tmp/opencode/refcrawl/` and is not committed. Set B's raw notes are
**in** the repo, as `replica/navibeat.md`, `replica/ampsonic.md`, `replica/mdvinyl-android.md`
and `replica/recon.md` — because they are text we wrote, and because the feature/architecture
recon and the design-language extraction are different lenses on the same references:

- `replica/*.md` — **what the apps do** (feature inventory, platform model, what we take/skip,
  where we beat them). Feeds `docs/competitive/README.md`.
- `docs/design-references/extracted/*.md` — **what the apps look like** (stage treatment,
  motion vocabulary, widget geometry, chrome materials). Feeds the design canon.

## Method, honestly stated

**Set A (2026-09)** was measured at scale. Per site: a computed-style item audit of up to 2,500
elements (`items/<site>.jsonl`), a full-viewport screenshot per item page, a gallery tile
census, and one accessibility probe (`a11y.json`). Aggregates in `STATS.md`; contact sheets
built with ImageMagick `montage`. Totals: **559 item audits, 557 item screenshots, 1,239
gallery tiles, 10 a11y probes** over 10 sites, desktop 1440×900 and mobile 390×844.

**Set B (2026-10)** is **observed, not censused.** Public pages, App Store and Google Play
listings, a public interaction inventory, and a read-only APK inventory. That has three
consequences, and they are the reason the confidence scale below is used strictly:

1. **There are no `759`-style counts.** A claim like "radius ~20–24" is an eyeball read from a
   capture, not a computed value from 100 pages. Rows resting on such a value are marked
   **Low** and tested before they ship.
2. **Colour values from captures are approximate**, and screenshots compress and colour-manage.
   Where a value could be measured instead of guessed, the shipped design measures it — see
   `tests/e2e/glass-probe.spec.ts` and `src/lib/utils/contrast.ts`, which is why the glass
   envelope is a number (0.82 alpha, 20px) rather than "MD Vinyl looks like about this".
3. **The APK inventory is the one place with exact counts** (layout resources, drawables,
   animator/interpolator files, minSdk/targetSdk). Those are structural facts, not extracted
   assets — `replica/mdvinyl-android.md`'s guardrail is binding: no drawable, layout, string,
   palette file or line of code from any reference may be extracted, committed or shipped.

## Confidence scale (used in `decisions.md`)

- **High** — confirmed by more than one reference, or measured (a census count, a computed
  value, an APK inventory count, a passing test in this repo).
- **Medium** — one reference, plus a second corroborating observation of a different kind.
- **Low** — a single observation, or a visual read not backed by numbers. Must be validated by
  a probe or test before it changes shipped UI.

## Template used in `extracted/<reference>.md`

1. Identity — what the reference is, why it is in the set
2. Coverage — what was inspected, and by what method (censused vs observed)
3. Palette — values as observed, labelled by how they were obtained
4. Typography
5. Shape — radii, borders, shadows, spacing
6. Layout
7. Components observed — cards, filters, detail pattern, controls
8. Motion
9. Accessibility signals
10. Borrow for Resonance — specific and testable, or explicitly **skip**
11. Evidence pointers — where to re-check each claim

## Related repo docs (context this package was measured against)

- `DESIGN.md` + `src/design-tokens.css` — the actual source of truth (warm charcoal, amber,
  bounded glass **overlays** as of v3 — §2 "Surface materials"; §9 holds the specifications
  that set B motivates: accent system, motion vocabulary, configurable surfaces, widget,
  copy honesty)
- `docs/adr/0007-design-canon-v3.md`, `docs/adr/0008-bounded-glassmorphism.md` — the decisions
  set B produced, including the in-the-open amendment that lifted the glass ban
- `docs/competitive/README.md` — the 14-axis competitive matrix against all 102 apps in the
  Navidrome directory
- `replica/*.md` — set B's raw recon, in our own words
- `.impeccable.md` — brand personality: confident, dark-first, quiet luxury, fast, technical
- `docs/brand-guidelines.md` — a human summary of `DESIGN.md`; if it disagrees, `DESIGN.md` wins

## Coverage, and what is not covered

| Reference              | Kind                        | What was inspected                                                                |
| ---------------------- | --------------------------- | --------------------------------------------------------------------------------- |
| **NaviBeat**           | proprietary, multi-platform | feature page, Linux repo + README/install matrix, Navidrome listing               |
| **AmpSonic**           | proprietary, Apple-only     | home, Mac page, audio page (in detail), Navidrome setup guide, listing            |
| **MD Vinyl (iOS)**     | proprietary, iOS            | App Store listing + screenshots, 60fps.design public interaction inventory        |
| **MD Vinyl (Android)** | proprietary, Android        | shipped APK v2.6.7 — read-only structure inventory via `unzip -l` + `apkanalyzer` |
| **Apple Music Web**    | proprietary, SaaS           | logged-out `/us/new` player shell, light + dark captures                          |

Known gaps, stated plainly:

- **No measured motion values.** Durations and easings exist in MD Vinyl's compiled resources as
  named animators/interpolators, but reading values out of a dex/resource payload is a REA pass
  we have not run; the motion token durations ship as **our** values, chosen to match the
  reference's shape (speed variants + eccentric wobble) rather than copied.
- **No logged-in player screens.** NaviBeat/AmpSonic/Apple Music were studied logged-out or from
  listings, so player-internal states (queue editing, EQ curve interaction) come from
  documentation and descriptions, not from captures of the live UI.
- **Android MD Vinyl is the newest snapshot** (2.6.7) against an older iOS listing (3.8.2);
  anything present in both snapshots is treated as the stable pattern.
- **Mood/market colour is not evidence.** Screenshots were read for structure, geometry and
  material — not to match a mood board pixel for pixel.
