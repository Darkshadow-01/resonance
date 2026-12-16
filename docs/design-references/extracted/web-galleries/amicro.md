# extracted — amicro (amicro.vercel.app)

> **Archived pack — 2026-09 web-gallery crawl.** This extraction belongs to the
> first evidence set: ten design/component galleries, machine-censused with
> computed styles. It is kept as the measured record behind `decisions.md` rows
> 1–15, and it is **not** the reference set the current canon rests on. See
> [`../../README.md`](../../README.md) and [`../../sites.md`](../../sites.md).

## 1. Identity

Dark component library of premium React micro-transitions. Closest structural match to Resonance:
same problem (dark UI, card grid, need for restrained motion) at small scale.

## 2. Coverage

153 gallery tiles across 5 category routes (buttons 38, loaders 100, cards 3, carousels 3, text 9),
153 screenshots, 5 list captures, 5 hover captures, 10 mobile captures. Gallery site — no per-item
detail URLs, so no item audits.

## 3. Palette (measured)

- Page/card surfaces: `rgb(18,18,18)`, `rgb(24,24,24)`, `rgb(19,19,19)`, `rgb(42,42,42)`
- Card border: `rgba(255,255,255,0.05)` 1px (loaders tiles, n=78)
- Text: `rgb(227,227,227)` primary, `rgba(237,237,237,0.6)` secondary, `rgb(118,118,118)` muted
- Sponsor accent: orange chip on `rgb(24,24,24)`

## 4. Typography

- Body `Outfit` 16px; h1 `Outfit` 46px w500 ls `-0.46px`
- Weights 400/500/600/700/900 seen; sizes include 9.5–13.5px for tile captions
- Caption pattern: 11–12px label + 9.5–10.5px description under each preview

## 5. Shape

- Loaders tiles: `199×199`, radius `16px`, pad `16px`, bg `rgb(24,24,24)`, border `1px rgba(255,255,255,0.05)` (n=78)
- Category tiles: radius `24px`, gap `12px`
- Other radii seen: 14, 28, 40, pill
- Shadows: effectively none (census returns `0 0 0 0`) — definition comes from border + bg step

## 6. Layout

- Header `1440px` sticky, centred hero, footer `1440px`
- 3-column preview grid desktop → single column mobile (390×844 captures)
- Filter row: pill tabs (`Buttons`, `Card Sprawl`, `3D Card Swirl`, `Loaders`, `Infinite Chevrons`)
  - sort control + grid/list toggle
- Footer: DIRECTORY / CRAFT & CREDITS / COMMAND LINE columns, CLI snippet with copy button

## 7. Components observed

- Preview card: dark surface, live micro-component centred inside, `label / subtitle` bottom-left,
  circular icon button bottom-right
- Pill filter tabs with active state, count badges (`2,591` GitHub star chip)
- Hero: eyebrow chips → two-line two-tone headline → two CTAs (white solid pill + outline pill)
- Sponsor row of small cards above the grid
- Editorial CTA banner mid-page ("Get Snigel" style) with author attribution line

## 8. Motion

The product itself is micro-transitions (hover/press states, magnetic fields, spring reveals).
Site-level motion is restrained: no scroll libraries observed in census, transitions carried by
components.

## 9. Accessibility signals (probe)

- `lang=en`, viewport meta, 1× h1, no heading skips, skip link present
- 82 buttons / 76 links, 1 link without accessible name; all images have alt
- Focus outline visible: `auto 3px rgb(255,255,255)`
- Body contrast **4.12:1** → below WCAG AA 4.5:1 for normal text (measured, rgb colours)
- **No `prefers-reduced-motion` stylesheet rule**

## 10. Borrow for Resonance

- **Card recipe**: bg step (`#181818`-ish over page `#121212`) + `1px rgba(255,255,255,0.05)` border
  - `16px` radius + `16px` pad, zero shadow. Maps 1:1 onto Resonance warm charcoal surfaces
    (`--card-radius` currently `--radius-xl` = 12px, album cards 8px with `--album-card-shadow: none`).
- **Caption pair**: 11–12px label over 9.5–10.5px muted meta under every preview.
- **Filter pill row + grid/list toggle** above any list of >12 items.
- **Do not copy**: body contrast 4.12:1, missing reduced-motion rule.

## 11. Evidence pointers

`refcrawl/galleries/amicro*.json`, `galleries/amicro*_list*.jpg`, `galleries/amicro*_mobile*.jpg`,
`STATS.md` § amicro / amicro_loaders tiles, `a11y.json`.
