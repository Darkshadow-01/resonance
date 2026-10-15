# extracted — godly.design

> **Archived pack — 2026-09 web-gallery crawl.** This extraction belongs to the
> first evidence set: ten design/component galleries, machine-censused with
> computed styles. It is kept as the measured record behind `decisions.md` rows
> 1–15, and it is **not** the reference set the current canon rests on. See
> [`../../README.md`](../../README.md) and [`../../sites.md`](../../sites.md).

## 1. Identity

Logo/wordmark inspiration gallery (claims 3,000+). In the set for its card recipe and side-rail
navigation, plus a serif display headline over a neutral UI.

## 2. Coverage

100 gallery tiles captured (`/logos/`), 100 screenshots, list ×3, hover, mobile ×2. Gallery-only —
no per-item detail audits.

## 3. Palette (measured, gallery page)

- Page `oklch(1 0 0)` white; card fill `oklch(0.967 0.001 286.375)` (light grey-blue), section
  bg `oklch(0.92 0.004 286.32)`
- Ink `oklch(0.145 0 0)`; secondary `oklch(0.54 0 0)`; blue link `oklch(0.554 0.046 257.417)`
- Warm accent `oklch(0.68 0.17 50)` (rating/brand dot)

## 4. Typography

- Body `ui-sans-serif` 16px; labels 10.4–13px; h1 `48px w500`
- Weights 400/500/600/700; letter-spacing `-0.6px` titles, `+0.3px` uppercase labels
- Card captions 11–12px

## 5. Shape — the reason it is in the set

- Tiles `357×250` (varied heights 250–483), **radius 16px**, **1px border `oklch(0.871 0.006 286.286)`**,
  **bg tinted `oklch(0.967 0.001 286.375)`**, **pad 8px** (100/100)
- No shadow anywhere — definition from fill + hairline + radius
- Pill chips radius `9999px`; small radii 4/6/8/12

## 6. Layout

- Sticky header `0/sticky`; **`aside 280px` sticky** + `nav 247px` category rail; `main 1160px`
- Serif-style display h1 ("Logos & Wordmarks Inspiration") over grid
- 3-up card grid desktop → 1-up mobile; mobile gets a **bottom pill nav**
- Page scroll 5900px — long editorial page, sections separated by whitespace not dividers

## 7. Components observed

- Logo card: tinted fill, logo artwork centred, name + category caption bottom
- Category rail with counts; search field in header
- Bottom floating pill nav on mobile
- Rating/award chips on featured cards

## 8. Motion

Static gallery; hover reveals logo animation previews (hover captures in `galleries/godly_hover.jpg`).

## 9. Accessibility signals (probe)

- `lang=en`, 1× h1, **1 heading skip**, **skip link present**
- 96 images 0 missing alt; 12 buttons 0 unnamed; **49 links without accessible names**
- **Focus outline `none 3px rgb(115,115,115)`** → not visible
- h1 contrast 2.58:1 (reliable) → fails AA; body contrast unreliable (oklch page)
- `prefers-reduced-motion` present; body 16px

## 10. Borrow for Resonance

- **The card recipe** (bg tint + 1px hairline + 16px radius + 8px pad, zero shadow) — the single
  most transferable pattern for Resonance's warm charcoal surfaces: swap tint for
  `#1c1a17`-level step and hairline for `rgba(255,255,255,0.06)`.
- **Sticky 280px category rail with counts** for library/playlist navigation.
- **Mobile bottom pill nav** — matches Resonance mobile layout plans.
- **Do not copy**: 49 unnamed links, invisible focus, 2.58:1 h1.

## 11. Evidence pointers

`refcrawl/galleries/godly.json`, `galleries/godly*.jpg`, `STATS.md` § godly, `a11y.json`.
