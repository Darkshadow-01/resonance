# extracted — skiper-ui.com

> **Archived pack — 2026-09 web-gallery crawl.** This extraction belongs to the
> first evidence set: ten design/component galleries, machine-censused with
> computed styles. It is kept as the measured record behind `decisions.md` rows
> 1–15, and it is **not** the reference set the current canon rests on. See
> [`../../README.md`](../../README.md) and [`../../sites.md`](../../sites.md).

## 1. Identity

Component library whose detail pages are a full-bleed preview canvas with floating chrome. In the
set for the warm off-white canvas and the "property panel" control pattern.

## 2. Coverage

106 item URLs enumerated; 100 item pages audited + 100 screenshots; 100 gallery tiles;
list ×4, hover, mobile ×2.

## 3. Palette (measured, n=100)

- Canvas `rgb(252,252,252)`, `rgb(245,244,243)` (warm off-white), `rgb(243,243,243)`
- Dark previews `rgb(18,18,18)`; chip bg `rgb(245,244,243)`
- Text `rgb(18,18,18)`, secondary `rgba(0,0,0,0.5)`, `oklab(0.182 0 0 0 / 0.7)`
- Accents: `rgb(0,191,255)` cyan (99), `rgb(77,195,152)` green (93), `oklch(0.685 0.169 237.323)` blue (72)

## 4. Typography

- Body `Inter` 16px (100/100); captions `Geist Mono` / `ui-monospace` (99)
- h2 18px w600; h3 mono 14px w500 (97) — mono used for labels/meta
- Display sizes inside demos: 30/36/48/60/96px with tight tracking `-0.8px` to `-1.5px`
- Weights 400/500/600 with occasional 700–900 in demos
- Buttons 12px w500, bg `rgb(245,244,243)`, radius 8, pad `0 10px` (90)

## 5. Shape

- Radii 6/8/12/16/24/32 + pill; **gallery media radius 16px** (n=100 tiles 394×222, media 394×222 r16)
- Shadows almost absent on chrome (`0 0 0 0` dominates); demo canvases carry their own depth
- Hairline `rgb(245,244,243) 0 0 0 1px` used as border

## 6. Layout

- Item detail: **no page chrome** — demo fills 1440×900 viewport, component centred, top-left mark,
  top-right icon cluster (open/copy/code), **bottom-centre floating pill** with tags + code snippet
- Some demos add a **right-hand property panel** with sliders (colour, blur, radius controls)
- Gallery: centred logo pill top-left, section titles with counts, 3-up preview cards with caption
  below, **sticky bottom filter toolbar**
- `header 688px sticky`, `aside 320px fixed`, `main 1440px`
- Mobile: single column, filter toolbar becomes bottom sheet

## 7. Components observed

- Floating pill toolbar (radius pill, hairline, light fill)
- Property/inspector panel with labelled sliders — controls live beside the artefact, not below
- Section title + count; tag chips with copy affordance
- Full-bleed dark art boards with oversized display type inside otherwise light UI

## 8. Motion

Micro-interactions are the product (hover reveals, spring inputs, counters, cursor trails).
Page chrome uses short transitions; the demos carry the movement.

## 9. Accessibility signals (probe)

- `lang=en`, **0 h1 on the components page**, no heading skips, no skip link
- 107 images 0 missing alt; 114 buttons, 2 unnamed; 107 aria-labelled
- Focus `solid 1px oklch(0.685 0.169 237.323)` — visible but thin
- Body contrast 8.2:1 (reliable) — passes; `prefers-reduced-motion` present; body 16px

## 10. Borrow for Resonance

- **Warm off-white canvas** (`rgb(245,244,243)`) is the light-mode mirror of Resonance's warm
  charcoal `#141210` — confirms the warm-neutral temperature direction.
- **Bottom-centre floating pill toolbar** — candidate for the mobile now-playing bar controls.
- **Controls beside the artefact** (property panel) — candidate for an expanded queue/equaliser
  drawer where sliders sit next to the waveform instead of under it.
- **16px radius on media** for album art tiles (Resonance album card is 8px).
- **Do not copy**: missing h1, 1px focus ring.

## 11. Evidence pointers

`refcrawl/items/skiper.jsonl`, `items/skiper/*.jpg`, `galleries/skiper.json`,
`STATS.md` § skiper, `a11y.json`.
