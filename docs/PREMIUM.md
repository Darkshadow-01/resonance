# Premium frontend — evidence notes

Captured 2026-10-27 from live pages (Playwright computed styles, REA passive DOM capture).
Firecrawl was unavailable (service error on every scrape/search), so no third-party write-ups are cited —
every number below was measured in a browser.

## What was measured

| Reference       | Surface                                         | Type                                                             | Radius               | Depth                                                                      |
| --------------- | ----------------------------------------------- | ---------------------------------------------------------------- | -------------------- | -------------------------------------------------------------------------- |
| Apple Music web | `#FFF`, section pt 12–28, sections 250–400 tall | 11/14, 12/15, 13/16, 15/20, 17/22 **700**, 34/40 **700**         | 5, 7, 8, 10          | shadow alpha 0.01 — effectively none                                       |
| Linear          | `#08090A`, surface `#0F1011`                    | Inter Variable, **14/24 400**, 13/19.5 **-0.13px**, 12/16, 10/14 | 4, 6, 8, 9, 12, 9999 | `inset 0 0 0 1px rgb(255 255 255 / .05)`, `inset 0 0 12px rgb(0 0 0 / .2)` |
| NTS             | `#000`, 1px white rules, 0 radius on cards      | Univers Condensed **700** at 12/14, 16/18, 22/24, 24/28          | 4 only               | none                                                                       |

Foreground ramps: Linear `#F7F8F8` → `#8A8F98` → `#62666D`. Three steps, no more.
Hover surfaces are `rgb(255 255 255 / .02 … .08)` — never a new colour.

## The five things that actually read as "premium"

1. **A short type scale with negative tracking.** Both premium products use 4–5 UI sizes and
   _negative_ letter-spacing that scales with size (−0.13px at 13, −0.165px at 15). Display type is
   set at 1.02–1.1 leading, not 1.3.
2. **Hairlines instead of shadows.** On dark, depth is `inset 0 0 0 1px rgb(255 255 255 / 5–8%)`,
   a top highlight, and a low-opacity wash. Drop shadows are reserved for floating layers only.
3. **Restraint in components.** Apple puts no play button on every card; NTS has no card chrome at
   all. One affordance per surface.
4. **Generous vertical rhythm, tight horizontal rhythm.** 96–120px between sections, 12–20px inside
   them. Section headers sit on a hairline, with `View all →` inline at 11px caps.
5. **Editorial asymmetry.** A 2/3 + 1/3 feature split, a full-bleed wash behind the hero, and one
   oversized serif line beat every equal-width grid.

## Resonance premium tokens (applied in the .figcraft rebuild)

```
canvas   #0D0B09      surface #14110E      raised #1A1714
line     #26221D      line-strong #332E28
text     #F7F4EF      text-2 #A29B92       text-3 #6E6860
amber    #E8A43A      coral #E07A5F        teal #5B9A8B
```

Type — display `Source Serif 4` 600; UI `Inter` 400/500/600; numerals `Inter` tabular.

| role       | size / line  | tracking |
| ---------- | ------------ | -------- |
| display-xl | 64 / 66      | −2%      |
| display-l  | 44 / 46      | −2%      |
| display-m  | 32 / 36      | −1.5%    |
| title      | 24 / 30      | −1%      |
| body       | 15 / 24      | −0.5%    |
| ui         | 13 / 20      | −0.4%    |
| meta       | 12 / 16      | 0        |
| label      | 10 / 14 caps | +10%     |

Spacing 4px base: 8 / 12 / 16 / 20 / 24 / 32 / 48 / 64 / 96.
Radii: 12 cards, 8 inputs, 999 pills, 2 progress. Nothing else.
Motion: 150ms hover, 260ms enter, `cubic-bezier(.2,0,0,1)`; opacity/transform only.
