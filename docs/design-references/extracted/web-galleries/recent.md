# extracted — recent.design

> **Archived pack — 2026-09 web-gallery crawl.** This extraction belongs to the
> first evidence set: ten design/component galleries, machine-censused with
> computed styles. It is kept as the measured record behind `decisions.md` rows
> 1–15, and it is **not** the reference set the current canon rests on. See
> [`../../README.md`](../../README.md) and [`../../sites.md`](../../sites.md).

## 1. Identity

Design gallery whose detail pages read as engineering spec sheets: metadata left, artefact right.
In the set for its information density and its chip/bookmark patterns.

## 2. Coverage

180 item URLs enumerated; 100 item pages audited + 100 screenshots; 199 gallery tiles (home 100,
websites 99; `/interface` returned 0); list ×3, hover, mobile ×2.

## 3. Palette (measured, n=100)

- Page `rgb(255,255,255)`; panels `oklch(0.955 0 0)`, `oklch(0.98 0 0)`, dark chip `oklch(0.15 0 0)`
- Text `rgb(11,11,11)` primary, `oklch(0 0 0 / 0.486)` secondary, `/0.267` tertiary (100 each)
- Category colours appear as chips: `oklch(0.68 0.22 300)` pink, `oklch(0.58 0.28 260)` blue,
  `oklch(0.7 0.238 48)` amber (gallery pages)

## 4. Typography

- Body `Inter` **13px** (100/100) — deliberately dense
- Secondary sizes 16px and 11px; weights 400/500 only
- Letter-spacing `-0.041px`
- Buttons 13px, radius `9999px` pill, pad `0 12px` (97/100)
- No h1 on detail pages — title is an `<h2>` at 13px

## 5. Shape

- Radii: `9999px` pill (100), `50%` avatars (97), `8px` cards (97)
- Shadows: hairline `0 0 0 0.5px` + `0 1px 1px` (97) and layered `0 2px 5px` + `0 10px 24px` (97)
  at 6–8% alpha — depth is soft and low-contrast
- Gallery tile `276×276`-ish, radius 8, no shadow

## 6. Layout

- Detail: `aside 220px` fixed meta rail + `main 1173px` + `aside 292px` right column
- Rail contents: title, creator avatar+name, description, then a labelled spec table
  (Category / Style / Colour / Tech / Date), attribution card, tag chips
- Gallery: 4-up masonry-ish grid, tight gap, hover overlay with save
- Mobile: single column, meta collapses above preview; scroll height fixed at 900 (viewport-fitted)

## 7. Components observed

- Spec table rows: 11–13px label/value pairs with `aria`-labelled chips
- Creator card: 36×36 avatar, name, platform icon (Figma etc.)
- Save / share hover overlay on tiles (dark `oklch(0.15 0 0)` scrim)
- Filter chip row pinned at top of gallery

## 8. Motion

Short hover states only; capture shows no scroll animation. Consistent with a 13px utilitarian UI.

## 9. Accessibility signals (probe)

- `lang=en`, 1× h1, no heading skips, no skip link
- 63 images 0 missing alt; 38 buttons 1 unnamed; 106 aria-labelled elements
- Focus `solid 2px oklch(0.15 0 0)` — visible
- Body contrast 21:1 (reliable, rgb) — passes AA/AAA
- **No `prefers-reduced-motion` rule**
- Body 13px — under the usual 16px baseline, tight for mobile

## 10. Borrow for Resonance

- **Two-column detail with a labelled key-value rail**: candidate layout for album detail and
  track inspector (Resonance `album/` route).
- **Pill buttons at 13px** with avatar chips — matches Resonance `--radius-full` usage.
- **Layered low-alpha shadows** (`0 2px 5px / 0 10px 24px` at 6–7%) as an alternative to Resonance's
  heavier `--shadow-md: 0 4px 12px rgba(0,0,0,0.4)` on dark.
- **Do not copy**: 13px body, missing reduced-motion, absent h1 on detail views.

## 11. Evidence pointers

`refcrawl/items/recent.jsonl`, `items/recent/*.jpg`, `galleries/recent*.json`,
`STATS.md` § recent, `a11y.json`.
