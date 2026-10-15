# Design Reference Evidence Package

Raw evidence gathered from 10 reference sites to ground the Resonance UI redesign in observed
reality instead of taste. **Status: approved at the 2026-09-27 checkpoint and implemented**
across six phases (tokens/components → Home + floating pill → album → search → player →
amber AA sweep → body floor / Browse pills / motion audit); `design-brief.md` §11 is the
implementation log, and every row of `decisions.md` carries its current status. This folder
stays as the record of method and evidence.

## Contents

| File                  | What it is                                                                                           |
| --------------------- | ---------------------------------------------------------------------------------------------------- |
| `sites.md`            | The 10 sites, what each contributes, exact capture counts, limitations                               |
| `extracted/<site>.md` | Per-site extraction: palette, type, shape, layout, components, a11y, what to borrow                  |
| `decisions.md`        | Decision table: Decision / Evidence / Confidence / Implementation consequence                        |
| `design-brief.md`     | The brief for the Resonance UI change — 11 sections, ending in the phase-by-phase implementation log |

Raw data (screenshots, computed-style audits, accessibility probe) lives outside the repo in
`~/tmp/opencode/refcrawl/` — it is 51 MB, so it is not committed.

## Method

- **Tooling**: project's Playwright (chromium), desktop viewport 1440×900, mobile 390×844,
  `--no-sandbox --disable-dev-shm-usage --disable-gpu`.
- **Four capture kinds per site**
  1. _Item audit_ — computed styles of up to 2,500 elements per page: font census, bg/text colour
     census, radii, shadows, letter-spacing, type scale, heading/button/nav specs, layout widths,
     element counts. Machine-readable, `items/<site>.jsonl`.
  2. _Item screenshot_ — full-viewport JPEG per item page, `items/<site>/NNN_*.jpg`.
  3. _Gallery tile census_ — per-card size/radius/border/shadow/pad/gap/media on list pages,
     `galleries/<site>.json`.
  4. _Accessibility probe_ — lang, h1 count, heading skips, skip link, alt coverage, accessible
     names on buttons/links/inputs, focus outline, body/h1 contrast, `reduced-motion` media query.
     One run per site homepage.
- **Aggregates**: `STATS.md` (852 lines) — top-N census values per site, item pages then gallery
  pages then tiles.
- **Visual review**: contact sheets built with ImageMagick `montage` in `sheets/`, read one at a
  time. Item sheets cover every captured item page for curated, recent, 21st, skiper, threeui,
  aicss; gallery sheets cover all 10 sites.

## Coverage

| Site              | Designs on site                        | Item audits          | Item screenshots         | Gallery tiles                        | ≥100 reached   |
| ----------------- | -------------------------------------- | -------------------- | ------------------------ | ------------------------------------ | -------------- |
| curated.design    | 171+ enumerated                        | 100 (+34 retry pass) | 100                      | 96 (3 pages × 32)                    | yes            |
| recent.design     | 180 enumerated                         | 100                  | 100                      | 199 (home 100, web 99)               | yes            |
| 21st.dev          | 131 enumerated                         | 100                  | 100                      | 100                                  | yes            |
| threeui.com       | 191 enumerated                         | 100                  | 97                       | 272 (browse/bg/buttons/hero/landing) | yes            |
| skiper-ui.com     | 106 enumerated                         | 100                  | 100                      | 100                                  | yes            |
| transitions.dev   | **43 total (site limit)**              | 43                   | 43 (+1 dup)              | 43                                   | capped by site |
| aicss.dev         | **16 total (site limit)**              | 16                   | 16                       | 16                                   | capped by site |
| godly.design      | 3,000+ claimed, 100 captured           | — (gallery site)     | 100 gallery shots        | 100                                  | yes            |
| undraw.co         | paginated, 160 captured (4 pages × 40) | —                    | 160 gallery shots        | 160                                  | yes            |
| amicro.vercel.app | multi-category, 153 captured           | —                    | 153 gallery shots        | 153                                  | yes            |
| **Total**         |                                        | **559 item audits**  | **557 item screenshots** | **1,239 gallery tiles**              |                |

Known gaps, stated plainly:

- `transitions.dev` (43) and `aicss.dev` (16) physically hold fewer than 100 designs. Their full
  inventory was captured instead of 100 samples.
- 3 of 100 threeui item screenshots failed (WebGL pages timed out on capture); their audits exist.
- `recent.design/interface` returned 0 tiles (client-rendered, no static cards).
- Contrast figures are only trustworthy where page colours are `rgb()/hex`. Sites using `oklch()`
  (curated, 21st, godly) returned unreliable values from the probe and are marked as such.
- Hover and mobile states were captured per gallery (`*_hover.jpg`, `*_mobile1.jpg`) but not
  systematically audited.

## Reproducibility

Pipeline scripts (kept outside the repo, in `~/tmp/opencode/`):

| Script                                                               | Step                                                                                                                        |
| -------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------- |
| `enumerate.mjs` + `enumerate-config.json`                            | discover item URLs per site → `refcrawl/enumerated.json`                                                                    |
| `crawl-items.mjs` + `items-config.json`                              | item audits + screenshots → `refcrawl/items/*`                                                                              |
| `capture-missing.mjs`, `capture-trans.mjs`                           | backfill pass (transitions `detail.html?t=` links are JS-driven, so item URLs were derived from `article.card .card-title`) |
| `crawl-galleries.mjs` + `gallery-config.json` / `gallery-extra.json` | list/tile/hover/mobile captures → `refcrawl/galleries/*`                                                                    |
| `stats.mjs`                                                          | aggregates censuses → `refcrawl/STATS.md`                                                                                   |
| `a11y-probe.mjs`                                                     | one accessibility pass per site → `refcrawl/a11y.json`                                                                      |
| ImageMagick `montage`                                                | contact sheets → `refcrawl/sheets/*`                                                                                        |

Launch flags everywhere: `--no-sandbox --disable-dev-shm-usage --disable-gpu`, Playwright chromium
bundled with this project (system Chrome is absent on this machine).

## Related repo docs (context this package was measured against)

- `DESIGN.md` + `src/design-tokens.css` — the actual source of truth (warm charcoal, amber,
  bounded glass **overlays** as of v3 — `DESIGN.md` §2 "Surface materials")
- `.impeccable.md` — brand personality: confident, dark-first, quiet luxury, fast, technical
- `docs/competitive-analysis.md` — product-level competitive context
- `docs/ui-ux-brief.html` — earlier 7-section brief; this package supersedes its visual-direction
  sections but not its breakpoints/icon/state specs
- `docs/brand-guidelines.md` — **stale, conflicts with the above** (see `design-brief.md` §11.2)

## Confidence scale (used in `decisions.md`)

- **High** — seen in ≥3 sites and present in the machine census with counts.
- **Medium** — seen in 2 sites, or 1 site plus a supporting census value.
- **Low** — single site, or visual read not backed by census numbers.

## Template used in `extracted/<site>.md`

1. Identity — what the site is, why it is in the set
2. Coverage — the numbers from the table above
3. Palette — exact values as measured
4. Typography — body, display, buttons, letter-spacing
5. Shape — radii, borders, shadows, spacing
6. Layout — widths, rails, breakpoints, mobile behaviour
7. Components observed — cards, filters, detail pattern, controls
8. Motion
9. Accessibility signals — from the probe
10. Borrow for Resonance — specific, testable
11. Evidence pointers — where to re-check each claim
