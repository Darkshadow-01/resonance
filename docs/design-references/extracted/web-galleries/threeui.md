# extracted — threeui.com

> **Archived pack — 2026-09 web-gallery crawl.** This extraction belongs to the
> first evidence set: ten design/component galleries, machine-censused with
> computed styles. It is kept as the measured record behind `decisions.md` rows
> 1–15, and it is **not** the reference set the current canon rests on. See
> [`../../README.md`](../../README.md) and [`../../sites.md`](../../sites.md).

## 1. Identity

Dark, mono-type gallery of Three.js components, shaders and landing sections. Evidence that a
fully monospaced chrome can carry a browsable library — Resonance already defines
`--font-mono: 'JetBrains Mono'` and uses it for technical surfaces.

## 2. Coverage

191 URLs enumerated; 100 item pages audited + 97 item screenshots (3 WebGL screenshot timeouts);
272 gallery tiles across browse (24) / backgrounds (100) / buttons (62) / hero (33) / landing (53);
5 list captures, hover, 2 mobile.

## 3. Palette (measured, n=100 item audits)

- Page bg `rgb(5,6,8)` (100/100); surfaces `rgb(10,11,13)`, `rgb(16,17,19)`, `rgb(19,20,22)`
- Surface tint: `rgba(255,255,255,0.027)` nav bg (100/100), `rgba(255,255,255,0.035)` panels
- Text: `rgb(138,143,152)` muted (100/100), `rgb(247,248,248)` bright (100/100), `rgb(10,11,13)` on light chips
- Accent: `rgb(137,221,255)` cyan on light-on-dark labels (50)

## 4. Typography

- Body `JetBrains Mono` 14px (100/100); secondary `Geist` on 2 pages only
- h1 `JetBrains Mono` 26px w400 ls `-0.75px`; h2 11px w400 (labels); h3 15px w400
- Sizes cluster 9–12px for metadata, 17–26px for titles; weights 400/500/600
- Letter-spacing positive on labels (`0.66px`, `0.88px`), negative on titles (`-0.45`, `-0.6`, `-0.75`)
- Buttons: mono 12px w400, bg `rgba(255,255,255,0.027)`, radius `5px`, pad `6px 6px 6px 12px`

## 5. Shape

- Radii: 3, 4, 5, 7, 9px + `999px` pills + 50% — small, mechanical
- Shadows near-absent; definition from `0 0 0 1px` hairlines (`oklab(.../0.08)`), 15 uses
- Tile media 362×203 in 364×220 frames, radius 0 (frame does the rounding)

## 6. Layout

- Sticky left rail `aside 260px` (nav 227px) with icon+label list, active item highlighted
- Main column `1116px`, header `1116px`, footer `1116px`; total 1440
- Item detail: title + description + meta chips → `Get Code` / `Copy Prompt` buttons top-right →
  full-width live preview canvas below
- Category pages repeat the same rail; sections titled with counts
- Mobile 390×844: rail collapses to top bar, grid to single column

## 7. Components observed

- Preview card: 16:9 media frame, title, one-line description, `PRO` / `FREE` badge, tag chips
- Chip filter row + "View all ↗" per section
- Search field with count (`Search 461 components`)
- Property/meta table on detail pages (mono key-value rows)

## 8. Motion

Component demos carry the motion (canvas/WebGL). Chrome transitions are short CSS state changes;
census shows no large transition durations on nav elements.

## 9. Accessibility signals (probe)

- `lang=en`, 1× h1, no heading skips, no skip link
- 30 buttons / 318 links — **0 without accessible names** (best in the set with aicss)
- Focus outline visible: `solid 2px rgb(247,248,248)`
- Contrast measured reliable: body **5.67:1**, h1 **17.32:1** → passes AA
- `prefers-reduced-motion` stylesheet rule present
- Body 14px (smaller than the 16px norm)

## 10. Borrow for Resonance

- **Mono metadata labels**: 11px mono, positive letter-spacing `+0.66–0.88px`, muted grey — for
  track/album meta rows, player readouts, status text. Resonance has the font already.
- **Hairline + bg-step definition instead of shadow** on dark surfaces (`0 0 0 1px rgba(255,255,255,0.08)`).
- **Sticky 260px rail with active-state highlight** — matches Resonance's existing Sidebar.
- **Do not copy**: 14px body and 9–12px meta run smaller than AA-friendly mobile targets.

## 11. Evidence pointers

`refcrawl/items/threeui.jsonl`, `items/threeui/*.jpg`, `galleries/threeui*.json`,
`STATS.md` § threeui, `a11y.json`.
