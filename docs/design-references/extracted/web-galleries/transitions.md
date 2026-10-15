# extracted — transitions.dev

> **Archived pack — 2026-09 web-gallery crawl.** This extraction belongs to the
> first evidence set: ten design/component galleries, machine-censused with
> computed styles. It is kept as the measured record behind `decisions.md` rows
> 1–15, and it is **not** the reference set the current canon rests on. See
> [`../../README.md`](../../README.md) and [`../../sites.md`](../../sites.md).

## 1. Identity

Motion library: "UI transitions for AI agents". In the set for card radius/shadow recipe and the
pill category filter with per-card action.

## 2. Coverage

**43 designs total on the site** — full inventory captured: 43 item audits, 43 item screenshots,
43 gallery tiles, list ×2, hover, mobile ×2. Item URLs follow `detail.html?t=<slug>`; cards are
`article.card` with `.card-title` (no anchors — links are JS-driven, which is why first
enumeration found only 1).

## 3. Palette (measured)

- Page `rgb(253,253,253)`; cards `rgb(255,255,255)`
- Ink `rgb(13,13,13)`; secondary greys ~`rgb(113,113,113)`
- Accent pink gradient mark in hero; `Pro` badges in violet-pink gradient text

## 4. Typography

- Body `Inter` 16px; h1 `Saans` 36px w500 ls `-0.18px`
- Card title ~14–15px, card description ~11–12px muted
- Buttons: black pill (13px) and white outline pill — two-tone CTA pair

## 5. Shape

- Gallery tiles `320×344`, **radius 24px**, bg white, pad 0, **layered soft shadow**
  `rgba(0,0,0,0.04) 0 1px 3px 0` + `rgba(0,0,0,0.06) 0 …` (43/43)
- Pill filter tabs (`All / Essential / AI Agents / Effects / Tools / Pro`) + search button
- Pro badge chip on gated cards

## 6. Layout

- Sticky header 1192/1425 with logo, nav (`Transitions`, `Skill`, `Refine`), search, `4.4` rating,
  `Getting` button, theme toggle
- Hero: eyebrow mark, two-line headline, sub-paragraph, two CTA pills, then `SPONSORED BY` chips
- Grid `main 1240`, 3-up cards; footer with sponsor CTA banner + link columns
- Mobile: hero scales, filters become a horizontal scroll strip, 1-up cards

## 7. Components observed

- Card: live demo area, `Animate` button under it, title + one-line description, copy icon
  top-right, Pro badge top-left
- Filter pill row with active state + search affordance
- Per-card primary action (Animate) — every tile is playable in place
- Sponsor/CTA banner blocks between sections

## 8. Motion

The content is motion; chrome is static. Component transitions run on spring/ease presets, all
triggered explicitly by the user (Animate button) — no autoplaying wall of movement.

## 9. Accessibility signals (probe)

- `lang=en`, 1× h1, no heading skips, **skip link present**
- 109 buttons 3 unnamed, 36 links 5 unnamed, 3 inputs 0 unlabelled
- Focus `auto 1px rgb(16,16,16)` visible; body contrast 5.16:1, h1 19.11:1 (reliable) — pass AA
- `prefers-reduced-motion` present; body 16px

## 10. Borrow for Resonance

- **Layered two-step shadow at 4–6% alpha on a 24px-radius card** — softer than Resonance
  `--shadow-sm: 0 1px 2px rgba(0,0,0,0.3)`; on dark surfaces this becomes a 1px highlight +
  dark ambient, never a heavy black drop.
- **Explicit play/Animate affordance per tile** — for motion-heavy cards (playlist shuffle,
  visualiser) give the user a trigger instead of autoplaying everything.
- **Pill category filter with counts** for genres/playlist filters.
- **Do not copy**: nothing structural — this is a light site; only shape and control patterns apply.

## 11. Evidence pointers

`refcrawl/items/transitions.jsonl`, `items/transitions/*.jpg`, `galleries/transitions.json`,
`STATS.md` § transitions, `a11y.json`.
