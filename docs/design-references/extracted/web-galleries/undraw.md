# extracted — undraw.co

> **Archived pack — 2026-09 web-gallery crawl.** This extraction belongs to the
> first evidence set: ten design/component galleries, machine-censused with
> computed styles. It is kept as the measured record behind `decisions.md` rows
> 1–15, and it is **not** the reference set the current canon rests on. See
> [`../../README.md`](../../README.md) and [`../../sites.md`](../../sites.md).

## 1. Identity

Open-source illustration library. In the set as a control: a content library that solves
pagination, border-only cards and a 5-up grid with almost no shadow.

## 2. Coverage

160 gallery tiles (4 pages × 40), 160 screenshots, list ×4, mobile ×2. Gallery-only — no item
audits.

## 3. Palette (measured, per page)

- Page `rgb(255,255,255)`; card fill white; card border `rgb(229,231,235)` (tile border census,
  40/40 per page)
- Ink `rgb(17,24,39)`; body `Mulish`
- Brand purple used in illustration previews and primary button (page-level)

## 4. Typography

- h1 `Mulish` **36px w800 ls -0.9px** — the heaviest display in the sample
- Body 16px; captions 12–14px
- Section labels 13–15px medium

## 5. Shape

- Tiles `139×104`, radius **0**, border `0px rgb(229,231,235)` visible as hairline on the card
  wrapper (census captures the border colour even where width reads 0 on the inner media)
- Card wrappers: white, 1px `#e5e7eb`, no shadow, no radius (40/40)
- Explicit pagination: `Page 1 of 41` with prev/next controls

## 6. Layout

- Sticky top nav `1440`; `nav 211px` left category rail; `main 1181px`
- 5-up grid desktop, 2-up tablet, 1-up mobile (mobile captures)
- Each card: illustration preview, name, download affordance
- Footer `1440`

## 7. Components observed

- Border-only white card (no fill step, no shadow)
- Left rail of categories; search + colour filter chips
- Pagination bar with explicit page count — not infinite scroll
- Per-card download button revealed on hover

## 8. Motion

Static. Hover only.

## 9. Accessibility signals (probe)

- `lang=en`, 1× h1, no heading skips, no skip link
- 43 buttons, 1 unnamed; 12 links, 0 unnamed; 3 aria-labelled elements (lowest ARIA density)
- Focus `solid 2px rgba(0,0,0,0)` → **effectively invisible**
- Body contrast 4.83:1 (reliable) → passes AA narrowly; h1 17.74:1
- `prefers-reduced-motion` present; body 16px

## 10. Borrow for Resonance

- **Explicit pagination with page count** — candidate for very large libraries/playlists instead of
  unbounded scroll (Resonance search results over 10k tracks).
- **Hairline-only card definition** — proves a card can exist with border alone when fills are
  close in value; useful where Resonance's surface steps are subtle.
- **Left rail + 5-up grid** density model for album grid (Resonance currently 4-up).
- **Do not copy**: transparent focus ring, 4.83:1 body (right at the edge).

## 11. Evidence pointers

`refcrawl/galleries/undraw*.json`, `galleries/undraw*.jpg`, `STATS.md` § undraw, `a11y.json`.
