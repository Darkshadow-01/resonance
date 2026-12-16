# extracted — Apple Music Web (logged-out player shell)

## 1. Identity

The logged-out Apple Music web player (`music.apple.com/us/new`) — light and dark captured. In the
set as the **polish and restraint** reference, and for one structural reason: the app shell is
Svelte, the same framework family as Resonance, so what it achieves is achievable here.

Feature-level design recon (in our own words): `replica/recon.md` §"From Apple Music Web".

## 2. Coverage

Observed: the logged-out `/us/new` shell at two scroll depths, in light and dark. **5 reference
screens** across the whole set-B recon (AM-S1 fold, AM-S2 scrolled; MV-S1/S2/S3 as noted in
`replica/recon.md`). No logged-in library or player-internal state was inspected.

## 3. Palette

Observed, approximate (from captures, not a computed-style census):

| Role              | Dark                   | Light         |
| ----------------- | ---------------------- | ------------- |
| Chrome (sidebar)  | near-black ≈ `#0a0a0a` | `#ffffff`     |
| Content           | ≈ `#1e1e1e`            | `#f5f5f5`     |
| Elevated          | ≈ `#2a2a2a`            | —             |
| Text primary      | `#f5f5f5`              | `#1d1d1f`     |
| Text secondary    | ≈ 60 % white           | —             |
| Accent (CTA only) | red `#fc3c44`          | red `#fc3c44` |

**The rule, not the values:** the chrome is **neutral** — near-black/white surfaces with exactly
one accent reserved for CTAs — so **artwork is the only colour on screen**. Resonance keeps its own
warm-charcoal ladder and amber (`DESIGN.md` §2/§4); the borrowed rule is that the chrome never
competes with the artwork, and a loud accent appears once per view (set A decision 7 already says
this; this reference is why it holds).

## 4. Typography

- One family, four jobs: page **40/700**, section **28/600**, body **14–16/400–500**, eyebrow
  **11px uppercase, +0.06em, gray**.
- The **eyebrow → header → chevron** rhythm: a small uppercase label, a section title with a `›`
  affordance, then a uniform grid.
- Captions sit **below** artwork with a tight 4–6px title/subtitle gap; only hero cards overlay
  text, over a bottom gradient scrim.

Resonance's type system comes from `DESIGN.md` §3 (Instrument Serif / DM Sans / JetBrains Mono) and
set A's measurements; this reference corroborates the **eyebrow + title + uniform grid** pattern
that `SectionHeader` already implements, and the caption-below-art rule.

## 5. Shape

- Artwork radius **~16px**, **no shadow**, **no overlay borders**.
- Pills are full-round; hero art ~16px.
- Elevation by **surface step**, not strokes — dark theme separates regions with background
  steps; where a hairline is used it is near-invisible.
- Section gap **~56–64px**; grid gap **~16–24px**; list rows **~56–64px** tall with **48px** art.

## 6. Layout

- Sidebar shell on desktop, content column with section shelves; a floating mini-player at the
  bottom.
- **Edge-peek shelves**: horizontal rows intentionally clip the next card at the viewport edge as
  the scroll affordance, with no scrollbar chrome.
- Dense rows with **hairline separators** rather than boxes.

## 7. Components observed

- **Quiet active states** — the sidebar's active item is a subtle lighter **pill**; icon and label
  keep the inactive colour, and the _surface_ does the signalling. Hover adds a fainter pill.
- **Eyebrow + section header + `›`** as a repeated rhythm above uniform grids.
- **Hero cards only** overlay text, over a bottom gradient scrim; everything else is captioned
  below.
- **Dense rows** with two-line title/artist stacks and trailing actions.
- **The floating mini-player as a translucent blurred pill** — the one deliberate piece of
  layering in the shell.

## 8. Motion

Restrained and functional: transitions rather than choreography, no autoplaying decoration
observed. The transferable rule is the one set A's decision 12 already encodes (gate decorative
animation behind an explicit trigger or reduced motion).

## 9. Accessibility signals

Not probed (set A ran the a11y probes). Apple's own platform guidance is the useful part, and it is
already reflected in our work: dark interface, no colour-only signalling, sufficient contrast,
reduced-motion honoured. **Our** bar remains the measured one in this repo.

## 10. Borrow for Resonance

**Take:**

- **Neutral chrome, artwork as the only colour** — with the accent reserved for CTAs, once per view.
- **Quiet active states**: a subtle pill and a surface step, never a saturated highlight. Our
  BottomNav/Sidebar active state already follows this; it is the reason the amber-on-glass
  problem in slice 18e was solved with a scrim rather than by tinting chrome.
- **Eyebrow → title → chevron** above uniform grids (shipped as `SectionHeader`), and **uniform
  artwork rules**: fixed radius, no shadow, no border, caption below with a tight gap.
- **Edge-peek shelves** as a scroll affordance with no scrollbar chrome.
- **Hairline rows, not boxes.**
- **Intentional layering** — a translucent blurred pill that is _isolated, translucent and
  centred_, and therefore reads as design. This is the reference that makes the case for the
  bounded glass tier (ADR-0008) rather than an argument against blur: the problem was never blur,
  it was blur **on the content plane** and text colliding underneath it. Our answer is the same
  shape — glass only on overlays, never the content plane, with the contrast guarantee moved onto
  a scrim (18e).

**Skip:** the content catalogue, editorial curation and subscription UI — none of it is ours; and
the macOS/web keyboard idioms as-is (we map to our own command palette).

## 11. Evidence pointers

`replica/recon.md` §"From Apple Music Web (polish & clean)" and its token block (explicitly marked
_approximate — eyeballed from captures_), plus the AM-S1/AM-S2 rows in the reference-screens table.
Captures stay gitignored in `replica/screens/`.
