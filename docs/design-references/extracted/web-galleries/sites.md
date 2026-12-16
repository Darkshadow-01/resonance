# Set A — sites inspected (2026-09 web-gallery crawl, archived)

> **Archived pack — 2026-09 web-gallery crawl.** This is the site table and capture summary of
> the first evidence set, kept as the measured record behind `decisions.md` rows 1–15. It is
> **not** the reference set the current canon rests on. See [`../../README.md`](../../README.md)
> and [`../../sites.md`](../../sites.md).

Ten sites, all reachable (HTTP 200 verified before capture). Sorted dark-first, because Resonance
is dark.

| #   | Site                | URL                                   | Mode                          | Kind                         | Why it is in the set                                                                                          |
| --- | ------------------- | ------------------------------------- | ----------------------------- | ---------------------------- | ------------------------------------------------------------------------------------------------------------- |
| 1   | **amicro**          | https://amicro.vercel.app/buttons     | dark `rgb(18,18,18)`          | component library            | Closest structural twin to Resonance: dark card grid with hairline borders, pill filters, preview-first tiles |
| 2   | **threeui**         | https://threeui.com/browse            | dark `rgb(5,6,8)`             | component library (Three.js) | Proof that mono type + sticky left rail works in a dark technical UI; Resonance already ships JetBrains Mono  |
| 3   | **curated.design**  | https://curated.design/               | light `#ffffff`               | site gallery                 | Editorial serif/sans pairing, 4-up image grid, floating search pill                                           |
| 4   | **recent.design**   | https://recent.design/                | light `#ffffff`               | design gallery               | Dense 13px spec-sheet metadata, chip filters, save/bookmark overlays, two-pane detail                         |
| 5   | **21st.dev**        | https://21st.dev/community/components | light `#ffffff`               | component gallery            | One blue primary CTA hierarchy, hairline card frames, sidebar + sectioned browse, mobile bottom tab bar       |
| 6   | **skiper-ui.com**   | https://www.skiper-ui.com/components  | light warm `rgb(245,244,243)` | component library            | Preview-first detail pages: canvas dominant, chrome as floating pill + property slider panel                  |
| 7   | **transitions.dev** | https://transitions.dev/              | light `#fdfdfd`               | motion library               | 24px radius cards with layered soft shadow, pill category tabs, per-card "Animate" action, Pro badges         |
| 8   | **aicss.dev**       | https://www.aicss.dev/                | light `#ffffff`               | component library            | Two-tone hero headline, section header with right-aligned count, 12px card radius                             |
| 9   | **godly.design**    | https://godly.design/logos/           | light `#ffffff`               | logo gallery                 | Card recipe: 16px radius + 1px border + tinted fill + 8px pad; sticky 280px side rail                         |
| 10  | **undraw.co**       | https://undraw.co/illustrations       | light `#ffffff`               | illustration library         | Border-only cards on white, explicit "Page 1 of 41" pagination, 5-up grid                                     |

Extractions (one file per site, same 11-part template): the `*.md` files beside this one
(`amicro.md`, `threeui.md`, `curated.md`, `recent.md`, `21st.md`, `skiper.md`, `transitions.md`,
`aicss.md`, `godly.md`, `undraw.md`).

## Capture summary

| Site        | Item audits    | Item screenshots | Gallery tiles | Other captures                                             |
| ----------- | -------------- | ---------------- | ------------- | ---------------------------------------------------------- |
| curated     | 100 + 34 retry | 100              | 96            | list ×3, hover, mobile ×2                                  |
| recent      | 100            | 100              | 199           | list ×3, hover, mobile ×2                                  |
| 21st        | 100            | 100              | 100           | list ×5, hover, mobile ×2                                  |
| threeui     | 100            | 97               | 272           | list ×5 (browse/bg/buttons/hero/landing), hover, mobile ×2 |
| skiper      | 100            | 100              | 100           | list ×4, hover, mobile ×2                                  |
| transitions | 43             | 43               | 43            | list ×2, hover, mobile ×2                                  |
| aicss       | 16             | 16               | 16            | list ×4, hover, mobile ×2                                  |
| godly       | —              | 100              | 100           | list ×3, hover, mobile ×2                                  |
| undraw      | —              | 160              | 160           | list ×4, mobile ×2                                         |
| amicro      | —              | 153              | 153           | list ×14 (5 categories), hover ×5, mobile ×10              |
| **Total**   | **559**        | **557**          | **1,239**     | 50 list, 7 hover, 26 mobile                                |

## Limitations

1. **transitions.dev (43) and aicss.dev (16)** — full inventory captured, both under 100. Reported
   as site limits, not sampling.
2. **threeui** — 3 item screenshots failed (page.screenshot timeout on WebGL canvases). Audits for
   all 100 exist; thumbnails for 97.
3. **recent.design/interface** — 0 tiles; the route renders no static cards to the selector.
4. **godly / undraw / amicro** — gallery-only sites: no stable per-item detail URLs to audit, so
   evidence is tile-level census plus screenshots, not computed-style item audits.
5. **Browser** — system Chrome absent; all capture ran on the project-local Playwright chromium.
   No cross-browser rendering was captured.

## Why this set was replaced

It is a sample of **web component galleries**: strong evidence for cards, filters, type scale and
motion restraint (and it produced decisions 1–15, which still ship), but it can say nothing about a
now-playing stage, a vinyl platter, Android widgets, or whether a player chrome should carry blur —
because none of the ten is a music player. Set B (`../../sites.md`) is five that are. The
decision-by-decision record of the change is in `../../decisions.md`.
