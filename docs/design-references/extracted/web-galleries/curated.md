# extracted — curated.design

> **Archived pack — 2026-09 web-gallery crawl.** This extraction belongs to the
> first evidence set: ten design/component galleries, machine-censused with
> computed styles. It is kept as the measured record behind `decisions.md` rows
> 1–15, and it is **not** the reference set the current canon rests on. See
> [`../../README.md`](../../README.md) and [`../../sites.md`](../../sites.md).

## 1. Identity

Editorial gallery of live website designs. In the set for its serif/sans pairing and image-first
grid — the strongest "quiet luxury" typographic evidence in the sample.

## 2. Coverage

171 item URLs enumerated; 100 item pages audited + 100 screenshots (plus a 34-page retry pass for
first-run failures); 96 gallery tiles (3 pages × 32); list ×3, hover, mobile ×2.

## 3. Palette (measured, n=100)

- Page bg `oklch(1 0 0)` = pure white (100/100); panels `oklch(0.97 0 0)`, `oklch(0.93 0 0)`
- Text: `rgb(0,0,0)`, `oklch(0.22 0 0)` headings, `oklch(0.48/0.57/0.65 0 0)` stepped greys (100 each)
- Single accent `oklch(0.5596 0.174 34.81)` — warm red, used sparingly (CTA/heart)

## 4. Typography (the headline evidence)

- Body `Euclid Circular A` 16px (100/100)
- h1 `Hedvig Letters Serif` **36px w100** (100/100); h2 same face 30px w100
- Display letter-spacing `-2px`; other tracking `-0.192px`
- Weights only 100/300/400/500 — no bold display type
- Text scale 10/11/12/13/14/16/18/30/36/48; buttons 12px w400, radius 8px, pad 16px

## 5. Shape

- Radii 4/8/12px + pill; no large radii on content tiles (gallery tile radius `0px`, media 332×187)
- Shadow: `rgba(0,0,0,0.18) 0 1px 3px 0` — one restrained drop shadow

## 6. Layout

- Fixed nav `1440px`, main `1440px`, footer `1440px`
- Item page: serif h1 top-left + short description, tag chips, one large preview (1097×617), then
  secondary previews (352×264), attribution row
- Gallery: 4-up image grid, tight gap, title below image, category rail across the top
- Mobile: bottom floating pill `Search Curated`, plus a fixed ⌘K search pill on desktop

## 7. Components observed

- Editorial card: full-bleed image (radius 0) + serif-ish caption + tags
- Tag chip row with counts per category
- Floating search pill (bottom-centre mobile, bottom-right desktop)
- Footer email capture with input + button
- Sign in / Sign up pair in header (text + solid)

## 8. Motion

Minimal. Page-level transitions are standard 100–200ms state changes; no scroll-driven animation
observed in captures.

## 9. Accessibility signals (probe)

- `lang=en`, 1× h1, no heading skips, **no skip link**
- 41 images, 0 missing alt; 69 buttons, 0 unnamed; 53 inputs, 2 without labels
- 138 `aria-label`/`aria-labelledby`, 57 `aria-expanded`/`aria-selected` (best ARIA density in set)
- Focus outline `auto 1px rgb(93,93,93)`; `prefers-reduced-motion` present
- Contrast: probe returned unreliable values (page uses `oklch`)

## 10. Borrow for Resonance

- **Serif display over sans body at light weight**: Resonance already declares
  `--font-display: Instrument Serif` — the evidence says use it at ~30–36px, weight normal, tight
  tracking (`-0.05em`-ish), not bold.
- **Two-weight CTA pair** (text link + solid) instead of two filled buttons.
- **Floating search affordance** as a compact pill rather than a full-width bar.
- **Do not copy**: pure-white palette, 0-radius media, `oklch`-only contrast (untestable without a
  modern browser check).

## 11. Evidence pointers

`refcrawl/items/curated.jsonl`, `items/curated/*.jpg`, `galleries/curated*.json`,
`STATS.md` § curated, `a11y.json`.
