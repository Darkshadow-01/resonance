# ADR-0008: Bounded glassmorphism — overlays only, measured

## Status

Accepted (2026-10-15) — direction chosen by the project owner; the shipping envelope
calibrated by the slice-18a probe (`tests/e2e/glass-probe.spec.ts`).

**Amended (2026-10-18)** — the allow-list is widened from a component list to a _property_
("a bar that scrolling content passes beneath"), on the evidence of the bar-glass probe; see
[the addendum](#addendum--bar-glass-widened-by-a-property-not-a-list-2026-10-18) below. The
measured envelope, the fallback and the opt-out are unchanged.

Amends [ADR-0007](0007-design-canon-v3.md) (the glassmorphism ban), openly and in place.

## Context

- ADR-0007 kept "no glassmorphism" and explicitly rejected NaviBeat's frosted glass. The
  reason recorded for it in `docs/design-references/decisions.md` was **reference-driven**:
  none of the ten sampled sites used `backdrop-filter` in its shell. The last
  `backdrop-blur-sm` usages were removed in Phase 3c and the now-dead `--glass-*` tokens
  were deleted.
- **The reference set changed, so that reason no longer holds.** MD Vinyl ships glass as a
  first-class material — on Android through `dev.chrisbanes.haze` (`HazeSourceNode` /
  `GraphicsLayer`, `BlurEffect(renderEffect = …)`, plus **pre-rendered blur assets** for
  API < 31), and on iOS as a translucent pill with `backdrop-blur` measured at **20–40px**.
  Apple's own web recipe is `backdrop-filter: saturate(180%) blur(20px)` with an
  ~0.8-alpha tint (`rgba(255,255,255,.8)` light, `rgba(22,22,23,.8)` dark).
- Re-examining a rejection is not the same as reversing it. The concerns ADR-0007 actually
  named — **contrast over unknown backdrops** and **paint cost** — are still live. Slice 18a
  was therefore run _before_ any token was written, to settle both with numbers.
- Measured (tokens read from the live document; worst case = text over pure-**white**
  artwork, then pure-**black** artwork — the two extremes, so no artwork can fail if both
  pass):
  - `--color-surface-1` beats `surface-2` at **every** alpha: in a dark theme with light
    text the darker fill wins against both extremes, so the chrome fill steps **down** the
    ladder rather than up.
  - `--text-primary` clears AA (4.5:1) from alpha **0.65**; at 0.82 its worst case is
    **9.05:1**.
  - `--text-secondary` reaches 4.5:1 only at alpha **0.90 + scrim 0.18** (ceiling 4.63) —
    i.e. only when the surface is effectively opaque. At 0.82 it is **3.53:1**.
  - Chromium resolves `blur(20px) saturate(1.8)` and does **not** recognise
    `-webkit-backdrop-filter`.
  - Paint cost over a scrolling 200-row list, identical content, glass bar vs solid bar:
    **+46 % p50 at 20px, +58 % at 30px, +85 % at 40px**.
- Two things CSS cannot reproduce, stated rather than faked:
  - **Vibrancy.** Apple's material lifts _secondary_ text toward the foreground; there is
    no CSS equivalent. That is exactly why the measured secondary ceiling is so low, and it
    is the honest shape of the fidelity gap.
  - **Desktop show-through.** The Tauri window is opaque, so glass blurs in-app content
    only — never the desktop behind it.

The owner's directive is explicit: match MD Vinyl and Apple Music as closely as possible,
default **on**, on **both** Android and desktop.

Options considered:

1. **Keep the ban.** Rejected: its recorded reason is false against the current references,
   and the treatment has been asked for on both platforms.
2. **Adopt glass as a general surface treatment** (cards, rows, page backgrounds).
   Rejected: the probe prices a blurred overlay at roughly **+46–85 %** frame time, and a
   content plane full of such layers would spend that everywhere for a look that mostly
   hides the content it sits on.
3. **Bounded glass** — a closed allow-list of overlay surfaces, a measured envelope, a
   solid fallback and a user opt-out.

## Decision

Adopt option 3.

**Glass is an overlay material, not a surface colour.** It may appear only on: the
now-playing bar; the ambient art backdrop behind it and the full-screen player; the queue
sheet; dialogs and their scrims; and toasts. It must **never** appear on the content plane —
cards, list rows, or any list or page background. This is the canon's existing "transient
surfaces come forward" idea, with translucency as the mechanism instead of a surface step.

> **Amended 2026-10-18 — read the addendum before applying this paragraph.** The surface list
> above is replaced by a property (_a bar that scrolling content passes beneath_), so nav bars
> and page sticky headers are in scope and the desktop sidebar is explicitly out. The envelope
> (20 px, `saturate(180%)`, 0.82), the fallback and the opt-out are unchanged.

**The envelope is measured, not chosen by eye:**

- fill `--color-surface-1` (not `surface-2` — the probe shows darker wins);
- fill alpha **0.82** (primary worst case 9.05:1; within a step of Apple's 0.8);
- blur **20px** (the cheapest radius measured; 30px and 40px cost 58 % and 85 %);
- `saturate(180%)`;
- both `backdrop-filter` and `-webkit-backdrop-filter` are declared, and whichever the
  engine understands applies.

**Hierarchy on glass comes from size and weight, not colour.** Because no alpha that still
reads as glass can carry a text _colour step_ over arbitrary artwork (the measured
secondary ceiling above), a glass surface carries `--text-primary` only. Secondary or muted
text that must sit on glass is promoted, or moves onto a solid sub-surface inside the
glass. This cost is accepted knowingly; it is as close as CSS gets to vibrancy.

**Always degradable, never load-bearing.**

- **Solid fallback** — under `@supports not (backdrop-filter: blur(1px))` the same surface
  renders as opaque `--color-surface-1`. Nothing depends on the blur rendering.
- **Opt-out** — a "Reduce transparency" setting (default off, so glass is **on** by
  default) and `prefers-reduced-transparency: reduced` both force the solid path.
- **Cost guard** — the ambient backdrop is static, not animated, and at most one blurred
  layer may stack over another in a region.

**Naming.** The resurrected `--glass-*` token names are reused deliberately, so code
archaeology shows the Phase-3c deletion was **superseded, not accidental**.

**Reject:** blur on the content plane; pre-rendered blur bitmaps (MD Vinyl renders them for
API < 31, but our WebView gives real runtime blur at Android API 26+ — an advantage to be
verified rather than discarded); bespoke per-surface blur values (one envelope, until a
probe justifies more); glass as the background of any scrollable list.

## Consequences

- ADR-0007's ban is **amended here, in the open** — not edited quietly out of that record.
  Its contrast and paint-cost concerns remain in force, and 18a exists because of them.
- `DESIGN.md` v3 gains a glass tier section; `docs/design-references/decisions.md` and
  `design-brief.md` are corrected where they assert that no sampled site uses blur.
- `design-enforcement.test.ts` gains a ratchet: `backdrop-filter` may appear **only** in
  `src/app.css`, never in a component; the shipped alphas are asserted against the composite
  contrast maths (`src/lib/utils/contrast.ts`) over **both** worst-case backdrops.
- Until slices 18c/18d land, nothing in `src/` uses blur; the probe stays green and the
  ratchet is trivially satisfied.
- **Risk — desktop paint cost is unmeasured.** The probe runs in Chromium (Blink), a fair
  proxy for the Android WebView but not for WebKitGTK. Support is expected (this box runs
  WebKitGTK 2.54.1, past the release where WebKit shipped unprefixed `backdrop-filter`) and
  the fallback covers its absence; the _cost_ is left explicitly unverified rather than
  assumed, and is owed as a real-app check before release.
- **Risk — mobile GPU variance.** A full-width blur over a scrolling list is the expensive
  case, and the probe quantifies it only on desktop-class headless compositing. On-device
  numbers are owed alongside the Android evidence row.

## Addendum — bar glass, widened by a property not a list (2026-10-18)

### Why it was reopened

The Decision above allows glass on "the now-playing bar" and forbids it on "the content plane".
The reference set has since gained a sixth member, **BitChord**
(`docs/design-references/extracted/bit-chord.md`; **GPL-3.0 — values and structure only, no code
or assets**), which ships the arrangement this ADR never considered: **glass on the navigation
bars**. Its own numbers sit on the far side of our envelope (≈0.40 tint at 8 dp against our 0.82
at 20 px), and that is only safe there because a scrim, a luminance-chosen content colour and an
inverted selection indicator carry contrast in the same design. So the number is not the lesson —
the _arrangement_ is, and the question it forces is whether this ADR's allow-list was drawn in the
right place: it names surfaces, and the thing that actually determines whether glass has anything
to show is a layout property.

### The measurement, taken before anything was widened

`tests/e2e/glass-probe.spec.ts` gained a second probe asking the only two questions that can
decide it — **does the bar have a backdrop at all**, and **what does blurring it cost** — and it
answers the first twice, geometrically (does the bar's box intersect the scroller's box?) and in
pixels (does the bar's own rendering change when the content beneath it scrolls?), because the
markup is exactly what the last envelope was argued from and should not have been. Headless
Chromium, 1280×720 and 390×844, fill `--color-surface-1` at 0.82 with `saturate(180%)`, scripted
scroll:

- **The desktop `Sidebar` has no backdrop.** `+layout.svelte` places it as a flex sibling of
  `<main>`, and `main` is its own scroll container, so the overlap is **exactly 0 px²** and the
  sidebar's pixels are **byte-identical** after scrolling the content 3 000 px. A
  `backdrop-filter` there samples a static background. It nevertheless cost frame time
  (+31 %/+57 %/−3 % in one run; +43 %/+57 %/+85 % in the next, the 40 px figure disagreeing in
  sign) — the whole price of a blurred pane for none of the effect.
- **The phone `BottomNav` does have one.** It is `fixed` and floats over `main`: ~24 800 px² of
  overlap, and its pixels change when the content beneath moves. Its cost arrives **as dropped
  frames rather than as a slower average** — p50 stays pinned at ~16.7 ms (vsync) while p95 climbs
  with radius: **18.3 ms shipped → 26.3 at 20 px → 27.5 at 30 px → 34.6 at 40 px**. One run broke
  the p50 budget as well (30 px +76 %, 40 px +114 %).
- **The two sticky page headers have one, but the overlap figure cannot say so.** Home's shelf
  header (`+page.svelte`) and the signed-out landing nav (`Landing.svelte`) are `sticky top-0`
  **children of the scroller** — inside `#main-content` by definition — so their boxes overlap it
  with or without a backdrop and that number is true and worthless. The probe therefore applies a
  **second notion**: _pinned_ — after the scroller advances 3 000 px, does the bar's viewport top
  stay put (within 1 px) while `scrollTop` moved? An in-flow element rides up with the content; a
  sticky one does not. Measured at both viewports: **pinned yes** (top 0 → 0 px while `scrollTop`
  went 0 → 2 117 px desktop and 0 → 2 916 px phone), **pixels changed → the backdrop is live**. That
  pair — pinned _and_ a live backdrop — is what admits the arrangement, and the probe now **asserts**
  it (unlike the nav bars, whose cost is report-only), because it is the evidence the allow-list is
  held to. Cost over the real shell, alpha 0.82, one run: desktop (header 1056×139) p50 21.5 ms
  shipped → **+122 % / +47 % / +72 %** at 20/30/40 px, p95 28.0 → 80.2 ms; phone (390×120) p50
  17.8 ms → **+60 % / +96 % / +31 %**, p95 48.4 → 55.8 ms. The radius ordering is **not monotonic**
  in either run, so — exactly as with the sidebar — the series supports "a blurred area this large
  costs materially more" and **not** a ranking of radii; the header is the largest blurred region in
  the app and therefore the figure most in need of the device checks owed below.

### Decision

**The surface list is replaced by a property: glass may appear on a bar that scrolling content
passes beneath.** That is the now-playing bar, the phone bottom navigation, and a page's own
sticky header (Home's shelf header; the signed-out landing nav). It still may **never** appear on
the content plane. A bar that nothing scrolls under is excluded **by the property**, which is why
the desktop sidebar is not glassed — not because bars are forbidden, but because there is nothing
behind it to blur. The advantage of a property over a list is that it is checkable: the probe's
overlap figure _is_ the check, and a layout change that moves content under (or out from under) a
bar changes the evidence rather than silently invalidating it.

**Applied 2026-10-18 to the whole admitted set.** The phone dock landed first (`BottomNav.svelte`);
Home's shelf header and the signed-out landing nav follow in the same wave, each deleting its
opaque `background` rather than repainting it. The landing nav's opaque fallback is the _same_
surface (`--bg-surface` = `--color-surface-1` = `--glass-bg-solid`), so its degradation is a
no-op; the shelf header previously sat on `--color-surface-0`, so where an engine has no
`backdrop-filter` it now takes the envelope's `surface-1` instead — one step lighter, the price of
one envelope rather than a per-surface exception, and measured against nothing that depends on it.

**The measured envelope is unchanged on the new surfaces: 20 px, `saturate(180%)`, fill
`--color-surface-1` at 0.82.** The probe measured 30 px and 40 px as _not reliably affordable_ on a
bar, so the widening inherits 20 px instead of reaching for a larger radius. The solid fallback,
the "Reduce transparency" opt-out and `prefers-reduced-transparency` apply to every surface added
here, and the one-blurred-layer cap is unchanged.

**A stated limit on fidelity.** The part of the reference's glass that reads as _liquid_ is an
**edge-refraction lens** — the backdrop is displaced at the rim, not merely blurred. CSS
`backdrop-filter` has blur and saturation and no displacement, so our rim is a hairline plus a
highlight standing in for refraction. That is an approximation and is to be named as one; the
"vibrancy" gap recorded above stands beside it.

**Reject:** glass on the desktop sidebar (measured to have no backdrop); a radius above 20 px on
any bar (measured, above); and taking the reference's 0.40 fill without the scrim-and-content-colour
mechanism that makes it legible there.

### Consequences

- `design-enforcement.test.ts` keeps `backdrop-filter` confined to `src/app.css`; the new surfaces
  consume the same `--glass-*` tokens and join the exact `consumers` allow-list there (now six
  files: the shelf header and the landing nav were added to the four), so a seventh surface still
  has to edit this ADR to pass.
- `glass-surfaces.spec.ts` asserts the **rendered** headers at both viewports — Home's via the
  authenticated fixture and the landing nav via a signed-out one — so the shipped class, not just
  the stylesheet, is what is checked. The stale "overlay surfaces only" surface list in the
  `app.css` header comment (missed when the dock landed) is corrected to the property in the same
  commit.
- `BottomNav.test.ts` asserted "no glass on the dock — explicitly off ADR-0008's allow-list". That
  assertion is the allow-list's other half and is replaced by the positive assertion in the same
  commit that applies the treatment.
- The probe is the standing evidence for the property; `docs/design-references/sites.md` records
  #6 as a deliberate, provisional exception to that set's protocol rule (it speaks YouTube Music),
  admitted because it answers a _material_ question with readable values.
- Still owed and unchanged: **on-device numbers** for the bar case, and WebKitGTK paint cost for
  the desktop.

### Addendum — 2026-10-28: the phone dock leaves the set

The design-doc redesign (design/resonance-design-system.figcraft, "Mobile 01 · Home") replaces
the floating glass pill with the doc's flat full-width tab bar: opaque `--color-surface-1`
fill, hairline top border, no `backdrop-filter`. `BottomNav.svelte` therefore leaves the
`consumers` allow-list (five files remain) and its test asserts the new bar. Nothing else in
this ADR changes: the material stays confined to `app.css`, and the remaining consumers are
unchanged.

### Addendum — 2026-12-15: Liquid Glass floating mobile chrome & sticky detail top bars

The mobile UI/UX upgrade introduces additive Liquid Glass specular rim and sheen classes
(`.glass-liquid`, `.glass-liquid-pill`, `.glass-liquid-circle`, `.glass-liquid-active`) built on
top of the exact calibrated `--glass-bg` (`rgba(28, 26, 23, 0.82)`), `20px` blur, `saturate(180%)`,
solid `--glass-bg-solid` fallback, `prefers-reduced-transparency` / `[data-transparency='reduced']`,
and `prefers-contrast: more` rules in `src/app.css`.

- **`BottomNav.svelte` returns to the floating dock set**: styled as a floating Liquid Glass capsule
  (`Home`, `Library`, `Downloads`, `Queue`) paired with a detached circular `Search` pill, paired
  with the floating capsule mobile mini-player directly above it inside the `< 15%` vertical chrome
  budget (`MOBILE_FLOATING_DOCK_SPEC`, verified in `tests/unit/mobile-liquid-glass.test.ts`).
- **`MobileGlassTopBar.svelte` joins the sticky bar set**: provides floating circular back +
  grouped right-hand Liquid Glass utility pills over scrolling detail heroes (`artist/[id]`,
  `album/[id]`, `playlist/[id]`).
- **`design-enforcement.test.ts` allow-list** is updated to the resulting 6 `.svelte` files
  (`ShortcutHelp`, `BottomNav`, `MobileGlassTopBar`, `FullPlayer`, `NowPlaying`, `Landing`), keeping
  content-plane cards and track rows strictly opaque/non-blurred.
