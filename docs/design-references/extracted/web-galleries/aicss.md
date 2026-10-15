# extracted — aicss.dev

> **Archived pack — 2026-09 web-gallery crawl.** This extraction belongs to the
> first evidence set: ten design/component galleries, machine-censused with
> computed styles. It is kept as the measured record behind `decisions.md` rows
> 1–15, and it is **not** the reference set the current canon rests on. See
> [`../../README.md`](../../README.md) and [`../../sites.md`](../../sites.md).

## 1. Identity

"UI components for AI Agents" — small, disciplined light library. In the set for headline treatment
and section-header pattern; it is also the most accessible site in the sample.

## 2. Coverage

**16 designs total on the site** — full inventory: 16 item audits, 16 item screenshots, 16 gallery
tiles, list ×4, hover, mobile ×2.

## 3. Palette (measured, n=16)

- Page `rgb(255,255,255)`; panels `rgb(240,241,243)`, `rgb(244,244,245)`, `rgb(250,250,250)`
- Ink `rgb(26,26,26)`; muted `rgb(161,161,161)`; dark chip `rgb(29,29,31)` / `rgb(11,13,18)`
- Accent green `rgb(52,211,153)` bg with `rgb(21,160,106)` text (12 uses) — success/streaming state

## 4. Typography

- Body `Inter` 16px; `Geist Mono` for code (16/16)
- Home h1 `Inter` **72px w500 ls -2.16px**; inner pages h1 34px w600 ls `-0.68px`
- h2 15px w600, h3 20px w600; label sizes 11–13.5px
- Weights 425/500/600 — mid weights, no 700+ body bolding

## 5. Shape

- Radii 8/12/pill + `72px`/`200px` curves on decorative blobs
- Cards `604×345` **radius 12px**, no shadow, hairline via `rgba(0,0,0,0.08) 0 0 0 0.5px`
- Shadow usage: `0 1px 2px rgba(0,0,0,0.05)` on 9 pages — nearly flat

## 6. Layout

- Sticky header `1425px`: logo left, centred links (`Components`, `Pricing`), right cluster
  (search, GitHub, `Sign in`, `Get Pro` black pill)
- Centred hero: two-tone headline, sub-paragraph, two CTAs (black pill + outline pill)
- Content = **section rows**: left title + right-aligned `N components` count, then 2-up demo cards
  with caption below (title + type label)
- `aside 260px sticky` docs rail on component pages
- Mobile: single column, hero preserved, counts retained

## 7. Components observed

- Demo card: light panel, live demo inside, caption row `Title / type` below
- Section header with trailing count
- Black solid + white outline CTA pair
- Code block cards with copy button; mono inline chips

## 8. Motion

Static chrome; demos animate on demand. No scroll libraries.

## 9. Accessibility signals (probe) — best in sample

- `lang=en`, 1× h1, no heading skips, **skip link present**
- 1 button / 35 links — **0 unnamed controls**, 0 images
- Focus `auto 1px rgb(16,16,16)` visible
- Body and h1 contrast **17.4:1** (reliable) — passes AAA
- `prefers-reduced-motion` present; body 16px

## 10. Borrow for Resonance

- **Two-tone headline**: first line full-contrast ink, second line ~40% grey at same size — cheap
  editorial device for empty states and section intros.
- **Section header with trailing count** (same idea as 21st) — consistent across both light sites
  that use it.
- **12px card radius + hairline + `0 1px 2px 5%` shadow** as the near-flat default.
- **Green success pair** (`#34d399` bg / `#15a86a` text) as a model for Resonance teal `#5b9a8b`
  state usage (download complete, scrobbled, synced).
- **Do not copy**: light palette only.

## 11. Evidence pointers

`refcrawl/items/aicss.jsonl`, `items/aicss/*.jpg`, `galleries/aicss.json`,
`STATS.md` § aicss, `a11y.json`.
