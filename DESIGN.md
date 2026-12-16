# Design System: Resonance (Audiophile Client)

> **v3 — 2026-10-15.** Canon revision for the new reference set (NaviBeat, AmpSonic,
> MD Vinyl, Apple Music Web — feature recon in `replica/*.md`, design extraction in
> `docs/design-references/`), driven by [ADR-0007](docs/adr/0007-design-canon-v3.md)
> and [ADR-0008](docs/adr/0008-bounded-glassmorphism.md). v2 built the warm-charcoal
> foundation and the audited AA work; **v3 keeps all of it** and adds a **glass tier**,
> plus four specifications the new references carry.
>
> **Status is marked per item and always means what it says:**
>
> - **Shipped** — in `src/` today, and a test fails if it stops being true.
> - **Specified** — the canon has decided it; it is **not built**. Each lands as its
>   own slice with a probe and a test (ADR-0007: "not as one large restyle"). Anything
>   unmarked in §1–§8 is Shipped.
> - Every number quoted here is **measured**, not chosen by eye — the audit or probe
>   that produced it is named beside it.
>
> **v2 → v3, section by section:** §2 gains _Surface materials_ (glass tier + the ambient
> backdrop and its scrims); §6 gains the vinyl motion vocabulary; §7's blanket
> glassmorphism ban becomes a bounded rule instead of a prohibition; §8 gains the four
> new ratchets; **§9 is new** (accent system, widget, copy honesty).

## 1. Visual Theme & Atmosphere

A warm, tactile, analog-inspired listening sanctuary. Resonance eschews the sterile, cold blue-gray glass and purple neon of generic contemporary music apps in favor of an heirloom physical audio component aesthetic: the brushed dark charcoal faceplates of classic McIntosh and Marantz hi-fi amplifiers, the warm glow of vacuum tubes (`#E8A43A`), the physical texture of heavy vinyl gatefold sleeves, and the precision of analog VU meters.

- **Atmosphere:** Deep, warm, calm, focused, tactile.
- **Density:** Daily App Balanced (Level 5-6) — generous spacing around large album art, paired with precision tabular monospace data for audio specifications.
- **Variance:** Offset Asymmetric (Level 6-7) — breaking uniform card grids with hero album features, editorial serif section headings, and dynamic list-to-grid transitions.
- **Motion:** Tactile Mechanical Physics (Level 4-5) — snappy spring depressions on click (`scale(0.98)`), smooth 180ms decelerations, and animated 3-bar VU equalizers on active tracks.

---

## 2. Color Calibration & Semantic Roles

Strict single-palette warm charcoal foundation. Zero pure black (`#000000`), zero cold slate/blue, zero neon glow.

### Canvas & Surface Hierarchy

- **Canvas Base (Surface 0)**: `#141210` — Primary viewport background; deep warm charcoal with olive/amber undertones. Prevents OLED black-smear.
- **Surface 1 (Sidebar / Bottom Nav / Player)**: `#1C1A17` — Elevated structural panels.
- **Surface 2 (Cards / Inputs / Insets)**: `#252220` — Interactive containers and track row hover targets.
- **Surface 3 (Elevated Floating Panels / Toasts)**: `#2E2A26` — Overlays, popovers, and active menu items.
- **Surface 4 (Active / Pressed Highlight)**: `#373229` — Tactile pressed depth. (A fifth step, `#403A30`, existed as `--color-surface-5` and was removed unused by ticket 27; the ladder is 0–4.)

### Accents & Signatures

- **Tube Amber (`#E8A43A`)** — Primary brand signature. Vacuum tube filament warmth. Used for primary playback CTA, active navigation icons, seek bar progress, and focus rings.
- **Soft Coral (`#E07A5F`)** — Secondary emotional accent. Used for Star / Favorite indicators, notification dots, and live playback badge pings.
- **Studio Teal (`#5B9A8B`)** — Tertiary utility accent. Vintage tape deck VU meter balance. Used for Hi-Res audio badges (`FLAC 24-bit`) and offline download complete states.

### Typography & Content Tone

- **Linen Cream (`#F0EDE8`)** — Primary text, headings, track titles. High contrast against Surface 0 without glare.
- **Muted Warm Gray (`#9A9490`)** — Secondary text: artist names, tab labels, time displays.
- **Tertiary Gray (`#95908B`)** — Album titles in track rows, minor subtitles.
  Re-measured from the legacy `#807A74`: **5.9:1** on Canvas (`#141210`), **5.5:1** on
  Surface 1, **5.0:1** on Surface 2, **4.5:1** on Surface 3 — AA (4.5:1) everywhere, and
  still one clear step below secondary (`--text-secondary` is 6.8:1 on Canvas).
- **Deep Muted (`#8F8A85`)** — Deepest text tier (`--text-muted`, timestamps/disabled
  metadata). Legacy `#6B6560` measured 3.7:1 on Canvas (fails AA). `#8F8A85` measures
  **5.5:1** on Canvas, **5.1:1** on Surface 1, **4.6:1** on Surface 2, and **4.2:1** on
  Surface 3 — AA on Canvas/Surface 1/2, and ≥3:1 (AA-large / non-text threshold) on
  Surface 3. That Surface 3 residual is the one documented gap: closing it would need
  ~`#97918c`, which collapses the tertiary/muted step; flagged as accepted.
- **Muted Border (`rgba(255, 255, 255, 0.08)`)** — 1px (`--border-w`) physical hairline boundaries.
- **Subtle Border (`rgba(255, 255, 255, 0.05)`)** — Table row and divider lines.

### Surface Materials — the glass tier (Shipped)

**Glass is an overlay material, never a surface colour.** Every surface above is defined by
fill + hairline. Glass is the one exception, and only where a surface must sit _over live
content and read as sitting over it_ — which is why it is bounded rather than banned.
ADR-0008 reopened v2's prohibition in the open; this is the canon it produced.

**The envelope is measured, not chosen.** `--glass-*` in `src/design-tokens.css`, the rules in
`src/app.css`:

| Token                        | Value                                           | Role                                                                 |
| ---------------------------- | ----------------------------------------------- | -------------------------------------------------------------------- |
| `--glass-bg`                 | `--color-surface-1` @ **0.82**                  | `.glass` fill (the darker _canvas_ step, deliberately not Surface 2) |
| `--glass-bg-heavy`           | `--color-surface-1` @ **0.88**                  | `.glass-strong` fill (sheets)                                        |
| `--glass-blur`               | `20px`                                          | blur radius                                                          |
| `--glass-saturate`           | `180%`                                          | saturation, so colour behind the glass stays alive                   |
| `--glass-bg-solid`           | `var(--player-bg)`                              | the opaque fallback — **the pre-tier look**, so degrading is a no-op |
| `--glass-border` / `-strong` | `var(--player-border)` / `var(--border-strong)` | edges                                                                |

Declared as both `backdrop-filter` and `-webkit-backdrop-filter`. Fill `--color-surface-1`
beats `--color-surface-2` at **every** alpha (slice-18a sweep) — the darker step is what keeps
primary text at **9.05:1** in the worst measured case.

**Three classes, three jobs:**

- `.glass` — **material only**: fill + blur. It draws no edge; the surface wearing it supplies
  its own hairline (the now-playing bar and the full-player header both do).
- `.glass-strong` — the sheet material: heavier fill **and** its own 1px border.
- `.scrim` — the dimming layer under a modal (Apple's _"dim to focus"_). Shares the family so
  **one file owns `backdrop-filter`** and the opt-outs cannot be forgotten for it; keeps its own
  darker fill (`rgba(0,0,0,0.55)`) and a much smaller blur (2px), because a scrim separates
  rather than carries content.

**Allow-list — the rule is a property, not a list (ADR-0008 addendum, 2026-10-18):** glass may
appear on a **bar that scrolling content passes beneath**, and nowhere else. That admits the
now-playing bar, the phone's bottom nav and a page's own sticky header; it **excludes the desktop
sidebar**, which is a flex sibling of the scroller — measured at **0 px² overlap** with
byte-identical pixels, i.e. nothing is behind it to blur. **Never** the content plane (lists,
cards, tables, routes), never a scrollable list's background, never two blurred layers stacked in
one region. The queue _sheet_ carries its glass on a wrapper in `FullPlayer.svelte`, not inside
`QueuePanel.svelte`, because the `/queue` route reuses that component as a page — a content-plane
use. This is enforced, not prose: see §8.

**Contrast contract — and its stated limit.** Primary text clears AA over **any** artwork on
the fill alone. **Secondary text cannot**: no alpha that still reads as glass can carry a
secondary text _colour step_ over arbitrary art (slice 18a measured the whole sweep). So
**hierarchy on glass comes from size and weight, never colour** — that is an accepted cost of
the material, not an oversight.

**The ambient backdrop, and why the scrim owns legibility.** Glass only reads as glass when
there is colour behind it, so the full-screen player paints a full-bleed artwork wash — and
puts every word that sits over it on a gradient that returns to `--bg`:

- `.ambient-wash` — the cover, `blur(80px) saturate(150%) brightness(45%)` at **0.70**.
  `brightness(45%)` is the load-bearing part: it caps _every_ channel at 45% of full, so a
  pure-white cover genuinely bounds every cover.
- The ambient tint is **ellipse-bounded** (explicit radii, not `farthest-corner`) so it cannot
  reach the text band.
- `.ambient-scrim-top` — `--bg` → transparent by **24%** of the viewport (the header band).
- `.ambient-scrim-bottom` — solid `--bg` from the bottom edge to **50%** of the viewport, faded
  out by **60%**. Text in the plateau therefore sits on `--bg` itself and keeps every audited
  pair at its **recorded** ratio instead of a new, unproven one.

The **50%** is measured, not round: the title's top edge sits at ~39% of the viewport from the
bottom in the worst real case (a 600px-tall window, where the content overflows and
`safe-center` stops centring). At the weakest guaranteed alpha inside that floor (0.90) all four
audited text tokens still clear AA against the white-cover worst case. **Remove the scrim and
secondary + muted fail** — asserted, so it cannot be mistaken for decoration. The geometry is
checked against the **rendered** bounding box in the e2e suite (§8), because this player is a
centred column with `vh`-sized art: a layout change can break the premise without touching any
value a unit test reads.

**Never load-bearing.** Every opt-out forces the opaque path, and **no component branches on
it** — the stylesheet owns the decision:

1. **"Reduce transparency"** (Settings → Playback, `resonance.reduce_transparency`) — default
   **off**, so glass is on by default; flips `<html data-transparency>` at layout init _before
   first paint_, so there is no frosted flash.
2. **`prefers-reduced-transparency: reduce`** — honoured unconditionally.
3. **`prefers-contrast: more`** — opaque fill plus a defined edge, applied as an inset shadow so
   the surface does not reflow by 1px when the preference flips.

**Not verified, and not claimed:** WebKitGTK paint cost (the probe runs in Chromium — a fair
proxy for the Android WebView, not for WebKitGTK), Android WebView blur cost, and desktop
show-through (the Tauri window is opaque). Owed as real-device checks before release.

---

## 3. Typographic Architecture

- **Display & Headings:** `Instrument Serif` (Italic + Regular)
  - Scale: `clamp(1.75rem, 3.5vw, 2.75rem)` for page titles and album headers.
  - Tracking: `-0.02em` tracking-tight.
  - Style: Italic accents for warm editorial presence. Minimum `leading-[1.15]` with `pb-1` descender clearance.
- **Body & Interface:** `DM Sans`
  - Scale: `text-sm` (**14px**) for navigation, track rows, labels, help text and actions,
    `text-base` (15px) for general copy. There is no 13px body tier — `--text-sm` was raised
    13px → 14px so nothing in the UI sits at the density recent.design's 13px body hit
    (decision 10, Medium-High). The review round cleared the last two stragglers
    (`.btn-sm` was still `0.8125rem`, and `Landing.svelte` still carried eight
    `text-[13px]` values); both are 14px now, so the claim is literally true across `src/`.
  - **12px floor rule**: `--text-xs` (12px) is metadata only — row subtitles (artist under
    title), counts, sizes, durations — never prose. Numeric metadata uses `.meta`
    (JetBrains Mono 12px, `letter-spacing: 0.06em`, `tabular-nums`).
  - **Uppercase micro-labels** (form labels, sub-section labels) use `.eyebrow`
    (JetBrains Mono 11px, `+0.1em`, uppercase) — the label size observed on threeui (11px
    labels, 100/100).
  - Humanist geometric sans with open apertures for maximum legibility on high-DPI Android and Linux desktop displays.
- **Technical Readouts & Tabular Data:** `JetBrains Mono`
  - Enabled with `font-variant-numeric: tabular-nums`.
  - Used for elapsed/remaining track duration (`03:42`), bitrates (`942 kbps`), track indices (`01`), and keyboard shortcut keys (`⌘K`).
- **Heading hierarchy (review round)**: one `h1` per page at `.heading-1`
  (`clamp(1.75rem, 3.5vw, 2.75rem)`) + `.heading-serif` — Home, Search, album, artist,
  playlist detail, Playlists, Browse, genre, settings, downloads, login all follow it.
  Sections are `.heading-2` (`SectionHeader`, `+error`), sub-sections and empty-state /
  queue-panel titles `.heading-3`. Playlist detail used to render its name twice (back-bar
  `h1` at `.heading-2` **and** a 36px faux-bold `h2`) — the hero `h1` is now the single title.
  - **The classes are the API.** `.heading-*` (plus `.heading-serif`) is the contract;
    `<Heading level={…}>` in `src/lib/components/Common/Heading.svelte` is optional sugar
    that assembles exactly those classes — three routes use it, nine set the classes
    directly. Both are correct; new pages should pick one and not mix the two within a
    page.
  - **The brand mark is not a heading.** `Sidebar` renders "Resonance" as a `<span>` —
    it used to be an `<h1>`, so every desktop page carried two `h1`s, and it was
    `font-bold` on Instrument Serif (400 only), i.e. a synthetic weight §3 bans for
    display type.
  - **`.eyebrow` is a legitimate third `h2` tier.** Settings, Browse and downloads head
    several sections with an 11px mono `h2` (`.eyebrow`) instead of `.heading-2` — an
    editorial label tier under the page title, not an oversight.
  - **Landing is the documented exception.** The signed-out page has no in-app chrome to
    compete with, so its hero `h1` is `.display` (sans 600) and its section intros run one
    tier larger than the rule above (`.heading-1` + `.heading-serif`). In-app pages follow
    the rule as written.
  - **`.display` ≠ `--font-display`.** `.display` / `.display-sm` are the _sans_ display
    tier (DM Sans 600: hero at `clamp(2.5rem, 6vw, 4.5rem)`, statement scale at
    `clamp(2rem, 4.5vw, 3.25rem)`); `--font-display` is Instrument Serif, reached through
    `.heading-serif`. `.display-sm` exists so a caller never has to half-override `.display`
    with an inline `font-size` (which inherited the hero's `line-height: 0.95` and
    `-0.045em` tracking at the smaller size).
- **Font loading**: the three families are **self-hosted**. `src/app.css` line 6 (after its leading comment)
  imports `./fonts.css` ahead of Tailwind, and `src/fonts.css` `@font-face`-es
  `static/fonts/*.woff2` (Instrument Serif, DM Sans 300–700, JetBrains Mono
  400/500) with `font-display: swap` — JetBrains Mono is requested at
  `wght@400;500` so `.eyebrow` (500) is a real weight rather than synthetic
  bold. No request ever leaves the app for fonts (no Google Fonts / CDN), which
  keeps `style-src 'self'` sufficient and makes `PRIVACY.md`'s "only your own
  server" claim literally true. `src/lib/services/__tests__/csp.test.ts` pins
  this: `app.css` may not import any remote stylesheet, and `fonts.css` may
  only reference `/fonts/` files that exist in `static/`.

---

## 4. Component Stylings & Interaction Cycles

### Buttons

- **Play/Pause Hero Button**: Full pill, solid `--color-amber-400` background, `#141210` dark icon, subtle top inner highlight (`box-shadow: inset 0 1px 0 rgba(255,255,255,0.25)`).
- **Amber foreground rule (all primary CTAs)**: any button filled with `--accent` /
  `--color-amber-400` uses the `#141210` (`--color-surface-0`) foreground and the same
  inset highlight — never white. White on `#e8a43a` measures **2.1:1** (fails AA);
  `#141210` on the same amber measures **8.8:1** (passes). Matches `.btn-primary`.
  _Evidence: decision 13 (AA 4.5:1, non-negotiable); `DESIGN.md` hero-button spec._
  The one white-on-amber-family pairing left is `::selection` (`background:
rgba(232,164,58,0.3)` + white) — at 30% alpha over the `#141210` canvas it composites
  to ≈ `#543E1D`, i.e. **≈10:1** (≈7.7:1 over Surface 3), so white is correct there;
  dark ink on that composite would measure ≈1.8:1. `--button-primary-text` was also
  still `var(--color-white)` (unused by any emitted rule) and now reads
  `var(--color-surface-0)`.
- **One implementation of that treatment.** `.btn-primary` (in `src/app.css`) is the only
  place the amber triple is written — it reads `--button-primary-bg` / `--button-primary-text`,
  not raw hex. Every CTA attaches the class and keeps its own geometry (`px-*`,
  `rounded-full`, icon sizes). The inline copies this rule used to depend on (album &
  playlist Play, settings Switch, FullPlayer/NowPlaying transport, login submit, `+error`
  retry, skip link, `EmptyState` actions) were how sibling pages drifted apart; `login`
  submit and `+error`'s "Try Again" were also `rounded-lg` while §4/brand-guidelines say
  full pill, and both are `rounded-full` now. **Accurate as of this pass:** `+error`'s
  secondary "Go Home" link is still `rounded-lg` (secondary action, not a `.btn-primary`
  CTA) — do not describe every `+error` action as a pill. Do not re-introduce the triple
  inline.
- **Tactile Feedback**: On `:active`, applies `transform: translateY(1px) scale(0.98)`, timed by
  the shared `--transition-fast` (140ms, ease-out) — one motion scale, no per-button durations.
- **Secondary Buttons**: Transparent background with a 1px `--border-w` hairline
  (`--button-secondary-border` → `var(--border)`), transitioning to `--color-surface-3` on hover
  (`--button-secondary-bg-hover`).
- **Filter pills / chips**: active state is a surface step + hairline (`--color-surface-3` fill,
  `--border`, `--text-primary`) — never an amber fill. Amber stays for the one primary CTA and
  for navigation accents (Home tabs, active pill-nav item, currently-playing row).
  _Evidence: transitions.dev All/Essential/Pro pills; threeui chip filters; decision 6._
  - **The one-line discriminator**: amber tint = _view/route selection and the current
    item_ (which of several screens am I on, where is playback); surface step = _subset
    selection within a list_ (which of these filters is on). The alphas are tokenized so
    the rule is enforceable rather than descriptive — `--accent-tint` (0.12, Home tabs),
    `--accent-muted` (0.15, bottom-nav), `--sidebar-item-bg-active` (0.10, rail),
    `--accent-tint-quiet` (0.08, current track row), `--accent-tint-border` (0.25) for
    the hairlines that go with them.
  - **Inactive state is one step down** — `--color-surface-1` fill with a transparent
    1px border (kept in the box so active/inactive don't shift). The Browse genre/year
    chips used to sit at `--color-surface-2` + visible hairline one row below the scope
    pills; the review round aligned them to the `FilterPills` pair so a single screen
    reads as one system.
  - **Semantics**: `role="group"` + `aria-label` on the row, `type="button"` +
    `aria-pressed` on each pill. A radio-group pattern would be marginally more accurate
    (single-select can't toggle off) but needs roving tabindex + arrow keys; for the 3–4
    pills we ship, `aria-pressed` + `role="group"` is the recorded choice.

### Cards (Album & Artist)

- **Geometry**: Aspect-square artwork with 12px corner radius (`--album-card-radius` → `--radius-xl`),
  the card itself a 1px hairline (`--album-card-border`, `rgba(255,255,255,0.06)`) over transparent or
  Surface 2 fill — definition by border + surface step, never by shadow.
- **Hover State**: Border brightens to `--album-card-border-hover` (`rgba(255,255,255,0.12)`) and the
  card fill steps to `--album-card-bg-hover`. Inner artwork scales (`scale-[1.04]`) inside an
  `overflow-hidden` frame. **No vertical lift, no drop shadow on cards** — elevation is reserved for
  overlays (menus, sheets, toasts) which use the softened `--shadow-*` scale (4–8% alpha, two layers).
  _Evidence: amicro (78/78), godly (100/100) and threeui all define cards by hairline + fill;
  no sampled gallery lifts its cards on hover; transitions.dev/recent.design shadows measure 4–8% alpha._
- **Hero / now-playing artwork**: 16px radius (`--artwork-radius-hero`).
- **Content Alignment**: Title in `DM Sans` font-semibold, subtitle in `var(--text-tertiary)`. Never truncated without clean ellipsis.

### Track Rows

- **Layout**: Clear grid columns (Playback trigger / index, Title + Artist, Album, Tabular Duration, Favorite Heart).
- **Live State**: Actively playing track displays the 3-bar animated VU equalizer indicator in `--color-amber-400` with track title illuminated in amber.
- **Hover State**: Highlights row background with `var(--color-surface-2)`, swapping track index for a quick-play arrow.

### Large Lists (Virtualization)

- **Component**: `VirtualList` (`src/lib/components/Library/`) windows any list past ~50 rows: only the visible slice plus a small overscan exists in the DOM, while top/bottom spacers preserve total scroll geometry — and `role="list"` + `aria-setsize`/`aria-posinset` keep announcing the full collection to assistive tech.
- **Grids**: album/artist card grids pass `gridClass`/`columns`; the caller's responsive grid classes (columns + `row-gap`) live on the root, the window steps in whole grid lines, and spacers span `grid-column: 1 / -1`.
- **Keyboard**: Arrow/Home/End move between rows across window boundaries (the next row is mounted before focus lands); focus and scroll position survive re-windowing. Used on Home (albums/artists tabs + starred sections), Search, Downloads, album tracks, playlist tracks, and the artist discography — never on shelves capped at render time (discover, listening-now).

### Vinyl Mode (Full Player, on by default)

- **Three modes** — `full` / `simplified` / `off`, persisted as `resonance.vinyl_mode`,
  **defaulting to `full`** (`DEFAULT_VINYL_MODE`; pre-ticket-42 `'true'`/`'false'` strings are
  still read as `full`/`off`). `off` keeps the plain square artwork exactly as designed.
- **When on**: the stage shows the sleeve at 65% width with the record beside it (55% disc, 20%
  overlap tucked behind the sleeve). The disc carries repeating-radial grooves, a centre label
  tinted from the extracted ambient cover colour, and a spindle hole — decorative only
  (`aria-hidden`), purely CSS.
- **Motion**: the disc turns under `full` only, and only while a track is actually
  playing _and_ the OS allows motion; `simplified` and paused both render it static. The speed is
  one of three named tokens (§9.2) — `spin-slow` by default, `spin-fast` or the eccentric `wobble`
  by preference. Reduced
  motion is cut twice: the JS gate (`prefersReducedMotion()`, shared with the crossfade) keeps
  the `.vinyl-spinning` class off, and `.vinyl-disc { animation: none }` under
  `@media (prefers-reduced-motion: reduce)` backs it up.

### Search & Inputs

- **Container**: Fully rounded pill with `var(--color-surface-2)` background and a 1px `--border-w` / `var(--border)` hairline.
- **Focus**: Amber hairline border (`var(--accent)`) with a subtle 3px warm ring (`box-shadow: 0 0 0 3px var(--focus-halo)` → `rgba(232, 164, 58, 0.2)`) — the one `.focus-halo:focus-visible` treatment; nothing else may hand-roll a ring.
- **Accessories**: Search icon left, keyboard chip (`⌘K`) and clear button right. No floating labels.

### Empty & Error States

- Composed geometric analog emblems (stylized vinyl grooves or cassette tape spools) in warm amber/coral silhouette.
- Direct, concise human messaging with clear immediate action CTAs.

---

## 5. Layout & Responsive Principles

### Desktop Viewports (`>= 768px`)

- **Fixed Sidebar**: 224px (`w-56`), non-collapsing, solid Surface 1 fill.
- **Main Viewport**: Asymmetric hero grid with "Recently Added" and "Featured Rotation" bento layout.
- **Persistent Bottom Player**: Full-width bottom dock containing track metadata, center playback cluster, scrubber bar, volume, and queue drawer toggle.

### Mobile Viewports (`< 768px`)

- **Viewport contract**: `src/app.html` ships `width=device-width, initial-scale=1,
viewport-fit=cover`, so the WebView draws _under_ the notch / gesture bar and the
  `env(safe-area-inset-*)` values the CSS reads are non-zero (without `cover` the page is
  letterboxed inside the insets and `env()` reports `0`).
- **Safe-area rule**: every inset is `calc(<base> + env(safe-area-inset-<edge>, 0))` **and**
  keeps its class-level fallback (`bottom-3`, `left-3`, `right-3`, …). The unitless `0` fallback
  makes an ignored/unsupported `env()` a no-op; the class-level fallback survives an invalid
  `calc()` (which drops the whole declaration), so the offset degrades to the base value
  rather than to nothing. Offsets are propagated to everything stacked above them:
  `main { padding-bottom: calc(11rem + env(…)) }` when a track plays (`5.5rem` when idle),
  the mini-player `bottom: calc(5.5rem + env(…))`, the sheet header
  `padding: env(top) env(right) 0 env(left)`, and the nav dock carries the side insets too.
  **The top edge is mirrored**: `#main-content { padding-top: env(safe-area-inset-top, 0) }`
  (in `src/app.css`, `0` on any window without an inset) reserves the status-bar band for
  every route; a `sticky top-0` child sticks to the _scrollport_ edge — above the scroller's
  padding box — so Home's shelf header and Landing's nav offset themselves with the same
  `env()`; `ToastContainer` uses `calc(1rem + env(top|right, 0))` and `SyncProgressBar`
  `env(top|left|right, 0)`. Symmetric rule: **fixed or sticky chrome gets an explicit
  `env()`; in-flow content inherits it from the scroller.**
- **Floating Pill Navigation Dock**: pill-shaped bar inset `12px` from the side/bottom edges
  (`left/right: calc(0.75rem + env(safe-area-inset-<side>, 0))`,
  `bottom: calc(0.75rem + env(safe-area-inset-bottom, 0))`), five focused destinations
  (`Home`, `Search`, `Browse`, `Playlists`, `Downloads`) with an amber chip for the active
  item. Glass + hairline + soft `--shadow-lg` (ADR-0008 addendum, 2026-10-18): the dock is `fixed`
  over the scroller, so content genuinely passes beneath it — the property the allow-list now names
  — and the bar probe measured the cost as affordable at the shipped 20px (p50 unchanged, p95
  18.3 → 26.3 ms) and not affordable at 30–40 px. The opaque fallback is the colour this dock wore
  before the tier (`--player-bg` and `--bg-surface` are both `--color-surface-1`), so degrading is a
  no-op rather than a near-miss. The rule that used to make this a `NO` was the surface list, and
  the list is gone. _Evidence:
  floating pill navs on four of the ten sites in the 2026-09 gallery sample (decision 11,
  confirmed 2026-09-27);
  reserve content space with `main { padding-bottom: 5.5rem + env(…) }` and park the
  mini-player at `bottom: 5.5rem + env(…)`._
- **Floating Mini-Player**: Pinned directly above the pill nav (`bottom: calc(5.5rem +
env(…))`), with tap-to-expand into the full-screen modal player sheet.
- **Touch Targets**: `>= 44px × 44px` physical tap targets. Implemented with a transparent
  `::after` halo — `.touch-44::after` / `.btn::after` in `src/app.css` (components layer),
  `width/height: max(100%, 2.75rem)`, centred with `left/top: 50% + translate(-50%,-50%)` —
  so a sub-44px control grows its _hit area_ without any pixel of layout moving. Rules:
  - every `.btn` (`base`/`sm`/`lg`/`ghost`) gets it automatically (`position: relative` is
    pinned on `.btn`/`.touch-44` so the halo anchors to the control);
  - opt in elsewhere with `class="touch-44"` on inline `a`/`button`s;
  - **use a real box instead** (`min-h-11 min-w-11`, icon-only controls also
    `inline-flex items-center justify-center`) where the halo would be clipped by an
    `overflow-*` parent, would reach a neighbour closer than two halos, or would hijack a
    larger tap area (home tab strip, `QueuePanel` Clear, settings `Switch`/`×`);
  - **opt out** with `class=""` where the control already sits on a bigger tap target —
    `AlbumCard`'s hover-gated star lives _inside_ the card link, so a 44px halo would
    steal the card's own corner taps;
  - **inputs never take a halo** (pseudo-elements don't render on them) — grow the padding
    (`py-2.5`/`py-3`) instead);
  - **sum the reaches before spacing anything**: each side grows `(44 − box) ÷ 2`, and the
    two sums have to fit inside the gap (meeting at equality is fine; overlapping steals the
    taps from whichever element paints later). Every cluster was re-added this way — brief
    rows 47 and 49 record the arithmetic and the two pairs left deliberately contested.
- **Touch gesture policy**: `touch-action: manipulation` in `@layer base` on every
  interactive element (kills the 300ms double-tap zoom lag); the custom seek sliders opt back
  out with an inline `touch-action: none`. `overscroll-behavior: none` on `html` and
  `overscroll-none` on `<main>` stop chained-gesture / pull-to-refresh scrolling of the app
  shell; `-webkit-tap-highlight-color: var(--accent-tint)` replaces Android's grey flash and
  `-webkit-text-size-adjust: 100%` disables WebView font-boosting.
- **Was "Measured, not fixed" — all four items closed (slice 12, 2026-10-15)**:
  1. **Track rows at 390px** — the playlist's title column resolved to ~34px ("Bre…")
     and album/artist/search rows to ~29px, with the playlist's fixed tracks overflowing
     under its reorder buttons. Fixed by the **shared mobile row grid** (`app.css`: one
     media-scoped 3-column template on the _base_ `.track-row-grid`, so the album header
     and the rows it must align with move together; Duration drops into the subtitle;
     the header's Time + spacer cells hide via `.track-row-time`). The playlist's side
     cluster hides below `md` and folds Move up / Move down / Remove into the row's own
     ⋯ menu (`TrackRow`'s `menuActions` snippet) — which also lifts the old fine-pointer
     dead end: below `md` the ⋯ is the one persistent cluster on every pointer type.
     Probed at 390×844: header and rows share `24px 178px 76px`, titles and durations
     render in full (`evidence/screenshots/playlist-phone-rowgrid-fixed.png`,
     `album-phone-rowgrid-fixed.png`).
  2. **Search clear** — `Clear query` now swaps into the palette chip's slot while a
     query is typed (the suppressed native cancel button had no replacement).
  3. Two entries were **already stale at re-audit**: the mobile FullPlayer sheet does
     have a dismiss (chevron-down button, header swipe-to-dismiss, Escape), and
     hover-gated controls are `display`-gated per pointer capability (P0-8; downloads
     and QueuePanel carry `[@media(hover:none)]:opacity-100`).
     Original audit tables: `docs/design-references/design-brief.md` §11 (rows 41–51).

---

## 6. Motion Philosophy & Micro-Interactions

- **One motion scale (ticket 27)**: durations are `--transition-duration-fast` 140ms /
  `-base` 180ms / `-slow` 260ms, declared in `@theme` so the `duration-fast|base|slow`
  utilities inline them, and bundled as `--transition-fast` (duration + `--ease-out`) for
  shorthand inside `<style>` blocks. Map old values: 100/120/150 → `fast`, 200 → `base`,
  300/500/700 → `slow`. `transition-all` and `duration-<number>` are banned (enforced by
  `design/no-transition-all` in ESLint and `design-enforcement.test.ts`); raw milliseconds
  may appear only in `animation` / `@keyframes` declarations (the 700ms spin, 160ms
  palette entry, 6s vinyl loop and the view-transition pair are deliberate animation
  durations, outside the transition scale). `--transition-spring` was removed as an unused
  fourth curve — press feedback uses `--ease-out` on `--transition-fast`.
- **VU Equalizer Animation**: 3-bar staggered vertical bounce keyframes on the playing track.
- **Star Toggle Pop**: Scale bounce `1.0 → 1.35 → 0.95 → 1.0` on toggle.
- **Landing motion (slice 13)**: the marketing page is the one surface allowed
  scroll-triggered reveals — nothing loops (the no-ambient-motion rule still
  holds). The hero stages its copy on the house 40ms `.stagger-N` rhythm via
  `.animate-fade-in` (the same pair the home shelves use), with the player mock
  landing last; the six below-fold sections reveal once on entry through
  `.scroll-reveal` (app.css: slow-end 260ms `--ease-out` from the motion
  scale). Reveals are progressive: the pre-hidden state is armed only by
  `Landing.svelte`'s `reveal` action when IntersectionObserver exists — no JS
  or no IO leaves every section visible, and the global reduced-motion rule
  below collapses the transition to an instant step. CSS only by decision —
  `motion-svelte` was evaluated and rejected (experimental v0.0.1, stale since
  2024-11, wraps the full Motion runtime for fades; Motion itself is reserved
  for springs/layout/gestures, none of which this page uses).
- **Prefers-Reduced-Motion**: Mandatory suppression of all transform/height/scale animations for users requesting reduced motion — the global rule in `src/app.css` zeroes `animation-duration`, `animation-delay`, `transition-duration`, `transition-delay` and `animation-iteration-count`, so staggered reveals (`.stagger-1…8`) cannot hold their start frame before snapping.
- **No autoplaying ambient motion**: there is no visualiser/`AudioContext` in the codebase; the only loops are the 3-bar VU indicator (runs while a track plays), the ambient colour transition (runs on track change), and the vinyl-mode record spin (runs only while a track plays, and is killed outright under `prefers-reduced-motion`) — all user-action gated (decision 12). View transitions and skeleton shimmer have their own reduced-motion overrides.
- **Vinyl motion vocabulary (Shipped — §9.2)**: the disc's speed is one of three named, CSS-only
  tokens (`spin-fast` / `spin-slow` / `wobble`), chosen by the _Record motion_ preference and
  defaulting to `spin-slow` — the value that shipped. Nothing here needs a runtime (a rotation is a
  `@keyframes` and a duration), and all three stay gated by the reduced-motion rule and the vinyl
  `full`/`simplified` preference. The eccentric `wobble` is a warped-record read, not a second
  animation: it is the same turn on an off-axis orbit.

---

## 7. Anti-Patterns & Banned AI Clichés

- **NO Pure Black (`#000000`)**: Use `#141210` charcoal to preserve OLED texture.
- **NO AI Neon / Purple Gradients**: Strictly amber, coral, and studio teal on warm charcoal.
- **NO Unbounded Glassmorphism**: blur is a material for **overlays**, never a surface colour.
  The v2 form of this rule ("remove all `backdrop-filter`") is superseded in the open by
  ADR-0008 — but what it was actually protecting is `§2 Surface Materials`, still banned:
  glass is confined to the allow-list, `backdrop-filter` may be declared in **exactly one
  file** (`src/app.css`), never on the content plane, never as a scrollable list's background,
  and never two blurred layers stacked in one region. Frosting an opaque dark div to make it
  look expensive is the anti-pattern; the allow-list is not a licence to do it.
- **Glass belongs to a bar that content scrolls under, and to nothing else**: the rule is a
  layout **property**, not a surface list (ADR-0008 addendum, 2026-10-18). The phone nav dock and
  a page's own sticky header qualify on the same terms as the now-playing bar. **The desktop
  sidebar does not** — it is a flex sibling of the scroller, so nothing is ever painted under it
  and a blur there spends frame time to show nothing (measured: 0 px² overlap, byte-identical
  pixels). "It is a bar" is not the test; "does content pass beneath it" is.
- **NO Inter Font**: Use `DM Sans` + `Instrument Serif` + `JetBrains Mono`.
- **NO Symmetrical 3-Card Columns**: Vary visual rhythm with asymmetric featured tiles.
- **NO Emojis as UI Icons**: Standardized Lucide audio icons with 1.8 to 2.2 stroke weight.
- **NO Generic Copy**: "Elevate your audio", "Next-gen player" banned; use direct, clean audio terminology (Track, Album, Artist, Queue, Sync).

---

## 8. Enforcement (ticket 27)

The rules above are executable, not prose. CI gate = `npm run lint` + `npm run test`.

- **ESLint (`eslint.config.js`, local rules — no new dependency)**:
  - `design/no-raw-hex` — components may not contain a raw hex colour; colour lives in
    `src/design-tokens.css` (comments are exempt, so prose may still quote a hex).
  - `design/no-transition-all` — no `transition-all` class or `transition: all`
    declaration in `.svelte`; use `transition-colors` / `-opacity` / `-transform` with
    `duration-fast|base|slow`.
- **`src/lib/utils/__tests__/design-enforcement.test.ts`** closes what per-file lint
  cannot see, repo-wide:
  - no raw px in `style="…"` / `style={…}` inline styles (one allowlisted dynamic site:
    `VirtualList`'s numeric `gap` prop) and the pre-ticket inline-style count (434) stays
    beaten;
  - every `var(--…)` reference resolves to a defined token (inline-set properties like
    NowPlaying's `--vol` count as definitions);
  - **zero orphan tokens**: every token in `design-tokens.css` / `app.css` is consumed
    via `var()`, a utility (`text-*`, `rounded-*`, `shadow-*`, …), or a build-time theme
    namespace (`duration-*`) — ticket 27 deleted 93 dead tokens (spacing scale, weight
    scale, card/badge/toast/player families, unused palette steps); the motion pass had
    already removed `--transition-spring`;
  - no off-scale font sizes (`font-size: <rem|px>` literals and `text-[Npx]` classes;
    `var(--text-*)`, `clamp()` display tiers and Artwork's relative `min()` are the scale);
  - single definitions: one `.spinner`, one `.spinner-inverse`, one
    `.focus-halo:focus-visible`, one definition per `.btn-*` variant, the dead
    `button[style*=…]` bridge stays deleted, and no hand-rolled `0 0 0 3px rgba` rings;
  - motion scale: the three theme durations hold 140/180/260ms, `duration-<number>` and
    raw-ms transitions are gone (animation/keyframe durations excepted), `transition-all`
    absent.
  - **glass allow-list (T28)**: `backdrop-filter` is _declared in exactly one file_
    (`src/app.css`) and never in a component; every declaration in that file belongs to a
    named material (`.glass`, `.glass-strong`, `.scrim`); and only the allow-listed surfaces
    may consume it — asserted against an **exact list of files**, so putting glass on a card
    fails a test instead of quietly shipping. **This ratchet caught a real bug on its first
    run**: the command palette's dialog scrim blurred outside the material _and_ ignored
    `prefers-reduced-transparency` entirely.
  - **bar-glass property (e2e)**: `tests/e2e/glass-probe.spec.ts` measures, for each nav bar,
    whether its box intersects the scroller's box **and** whether its pixels change while the
    content beneath scrolls — so "does content pass beneath it" is a figure the allow-list is
    held to rather than a reading of the markup. Measured cost of the phone bar at the shipped
    envelope: p50 unchanged, p95 18.3 → 26.3 ms; at 30–40 px the bar is not affordable. **A
    sticky child of the scroller needs a second notion** — its box overlaps the scroller by
    definition, so the probe adds _pinned_ (does the bar's viewport top hold still while
    `scrollTop` moves?) and **asserts** pinned + live backdrop for Home's shelf header and the
    landing nav at both viewports, because that pair is the evidence admitting them. Measured
    header cost: desktop p50 21.5 ms → +122/+47/+72 % at 20/30/40 px; phone 17.8 ms →
    +60/+96/+31 % — non-monotonic, so it supports "materially more" and not a radius ranking.
  - **glass + ambient contrast**: `glass-contrast.test.ts` pins the shipped envelope over both
    worst-case artworks, including the measured fact that secondary text _cannot_ clear AA on
    the fill; `ambient-contrast.test.ts` pins the wash and scrim envelope — all four audited
    text tokens clear AA on the plateau and at the weakest guaranteed alpha, and the scrim is
    proven **load-bearing** (without it, secondary and muted fail). Both parse the values out of
    the shipped CSS, so moving an alpha re-runs the maths rather than silently voiding it.
  - **glass geometry (e2e)**: `tests/e2e/glass-surfaces.spec.ts` asserts the **rendered**
    bounding boxes — text inside the scrim plateau, art top above the fade — at 390×844 and
    1280×720. The unit tests can only prove the maths is safe _given_ the text sits in the
    plateau; this is what proves the premise holds in the real layout.
- **`raw-error-audit.test.ts`** (ticket 05) + ESLint `redact/no-raw-error-text` cover the
  "no raw error text" rule; **`contrast.test.ts`** pins the focus/outline system (one
  drawn outline, no box-shadow rings on buttons, the login bridge's hex fills gone).
- **Reported, not failed** (deliberate exemptions): dynamic two-state inline styles
  (colour ternaries in `FilterPills`/`+page`/`genres`), `animate-spin` on decorative refresh icons
  and `VirtualList`'s prop-derived margin.

---

## 9. Canon v3 — Specifications

Four items the new reference set carries. The canon has decided them so their slices can be built
against a settled target, and each lands as its own change with a probe and a test (ADR-0007).
Status is labelled **per item**: do not describe an item as shipped until its heading says so.

**Shipped in slice 20:** §9.1 (accent presets) and §9.2 (vinyl motion vocabulary), each with its
ratchet test. **Specified, not built:** the §9.1 custom picker, §9.3, §9.4. §9.5's two rules are
enforced by `docs-claims.test.ts` and the copy sweep rather than by a slice of their own.

### 9.1 Accent system (Shipped: presets — custom picker still Specified)

**Amber is the accent today and it is the default, not a placeholder.** `--accent` aliases
`--color-amber-400`, with the tint/muted/light family (`--accent-tint`, `--accent-tint-quiet`,
`--accent-tint-border`, `--accent-muted`, `--accent-light`) and the one-accent-per-view rule (§4)
already enforced.

**Shipped:** three presets — **Amber** (default; byte-identical to the shipped token), **Coral**,
**Teal** — the three §2 already names. `src/lib/services/accent.ts` holds the base colours and
derives the whole family from the chosen base: the alpha ramp, the thumb glow, the focus halo,
and the ink on the accent fill. `applyAccentPreference()` writes them onto `<html>` before first
paint, so a non-default preset never flashes amber on load.

The slice also closed a latent drift it exposed: a dozen components wrote `var(--color-amber-400)`
_directly_ instead of `var(--accent)`, so the accent role and one literal colour had become the
same thing — a preset that moved only `--accent` would have moved half the UI. Those now read
`var(--accent)`. Deliberate exceptions: the brand mark (`Sidebar`'s amber→coral logo gradient) and
the rating stars — a gold star is a _rating_ colour, not the accent role.

**Still Specified (to add):** the **custom picker**.

- **The foreground is derived, never chosen.** Whatever fills with the accent takes its
  foreground from a computed contrast check: white on amber measures **2.1:1** (fails AA) while
  `#141210` measures **8.8:1**. The flip is black/white _by measurement_ — the automatic
  consequence of the AA rule in §4, not a second colour decision. `accentForeground()` picks
  whichever candidate wins by _measured_ ratio, so a preset added later cannot ship an unreadable
  label: there is nowhere to type the wrong answer.
- **An inaccessible accent is not shipped.** A closed preset set is what makes this hold: an
  arbitrary hex is not, so the custom picker needs a clamp-or-warn step (and UI for the warning)
  that is its own slice. Presets-only is the honest boundary — shipping a picker that could emit
  `#ff00ff` while this line stands would not be.
- **Ratchet obligation:** a token assertion over **every palette the picker can produce** — met
  today by `accent.test.ts`, which walks `ACCENT_PRESETS` and asserts each base clears AA as small
  text on the _lightest_ surface of §2's ladder plus the derived foreground on the accent fill.
  The contrast maths in `src/lib/utils/contrast.ts` was extracted for exactly this, so adding a
  preset is one array entry and the check is a loop, not a new harness.

### 9.2 Vinyl motion vocabulary (Shipped)

Three named CSS-only speed tokens — **`spin-fast`**, **`spin-slow`**, **`wobble`** — replacing
the single fixed `6s linear` loop (§4, §6). The reference treats rotation as a state machine with
speed variants; the values are recorded from it **as numbers in evidence** (never its code,
animators or art — `replica/` is the record).

Implemented with a `@keyframes` and a duration, no motion library (a rotation is not a reason to
wrap a runtime — same rule that rejected `motion-svelte` in §6). All three stay gated twice: the
`prefersReducedMotion()` JS gate that withholds `.vinyl-spinning`, and the
`@media (prefers-reduced-motion: reduce)` override that kills the animation outright — the media
rule is deliberately written after the three variant classes so a fourth variant cannot outrank
the accessibility rule.

`--motion-spin-*` / `--ease-*` live in `design-tokens.css`; the whole `animation` shorthand lives
in the variant class (`app.css`) because the shorthand resets `animation-play-state`, so a
separate pause rule would be silently overridden. `spin-slow` keeps the shipped 6s, so the default
experience does not move; the chosen variant is a preference (Settings → Playback → _Record
motion_), not a state derived from playback — see `prefs.ts` for why inventing a state machine
over signals the app does not have would be motion for its own sake.

### 9.3 Configurable surfaces (Specified)

Home rows become pinnable/hidable and the full player's button set becomes configurable —
**with opinionated defaults that ship**. This is the AmpSonic pattern: configuration is a way to
adjust a good default, never a prerequisite for using the app.

- The default layout must be the _recommended_ one out of the box; changing it is opt-in.
- **Configuration must not become a settings wall.** Every control added needs a reason it cannot
  be a good default, and the Settings page's existing shape (Playback / Appearance / Server
  sections) is the budget.

### 9.4 Android widget (Specified)

**2–3 sizes × light/dark, drawn from the `DESIGN.md` token set** — explicitly **not** bespoke
per-widget palettes. The reference ships a size matrix with per-size palettes; that multiplies the
contrast-audit surface for no gain over light/dark plus the accent (§9.1), so it is rejected as
part of the decision, not overlooked.

Not built: no widget layout exists in `src-tauri/gen/android/` today. When it lands it inherits
§2's surface ladder and the AA rules rather than re-deriving them.

### 9.5 Honesty in the UI copy (Specified)

Two rules, because an audiophile client's whole claim is that it tells you the truth about the
audio:

1. **The format badge shows what is _actually_ playing** — including when the server transcoded
   the stream. A badge reading `FLAC 24-bit` over a file the server sent as 128 kbps MP3 is a lie
   about the one thing this app claims to be precise about.
2. **"State the limit."** Where the platform cannot do something — casting and equivalent
   transports are the named case — say so plainly in the UI instead of shipping a dead control or
   an optimistic one. This is a copy rule with teeth: it is why the competitive matrix
   (`docs/competitive/README.md`) marks a missing capability instead of leaving a gap.

Copy for both lives **in this spec**, not inline in components.

### 9.6 Unified Spotlight (`Cmd/Ctrl+K`) & Metadata Truth (Shipped — Phase 1)

- **Self-hosted unified Spotlight (`CommandPalette.svelte`)**: `Cmd/Ctrl+K` searches local SQLite FTS5 (`Tracks`, `Albums`, `Artists`), local synced `Playlists`, `Lossless`/`Downloaded` facets, optional server `search3` fallback when local is empty, and all app commands — with zero external/third-party catalog queries.
- **No glass / no pill chrome**: `CommandPalette` remains strictly excluded from the `.glass`/`.scrim` allowlist (`design-enforcement.test.ts`). Scope filters use flat `--radius-md` buttons (`--accent-tint` active state), and track audio formats (`FLAC 24/96`, `Opus`) appear as unboxed `.meta tabular-nums` text rather than bordered pill badges.
- **Track-row & Signal Path truth**: `TrackRow.svelte` surfaces subtle unboxed `.meta tabular-nums` audio format tags (`FLAC · 24/96`, `24-bit`, `5.1`) on `md+` desktop rows while preserving the 390px mobile 3-column grid. Any channel downmix (`ITU-R BS.775 5.1 → Stereo`) or server transcode flows explicitly through `liveTrackFormat` into `formatSignalLine` and `SignalPathPopover`.

---

## 10. Version history

- **v3.2 (2026-12-15)** — Liquid Glass mobile UI/UX pass: adds specular rim/sheen tokens and
  `.glass-liquid-*` overlay classes over the unchanged `0.82 / 20px / saturate(180%)` glass
  envelope; restores floating Liquid Glass mobile `BottomNav` (4-tab capsule + detached circular
  `Search` pill) + floating capsule mini-player within the `< 15%` viewport dock budget; introduces
  `MobileGlassTopBar` on detail views; adds Sing-style focal synced lyrics, vinyl label metadata
  and pivoting tonearm, editorial home shelves, and vibrant 2-column browse category tiles.
- **v3.1 (2026-10-18)** — the glass allow-list stops naming surfaces and names a **property**:
  glass may appear on a bar that scrolling content passes beneath (§2, §7). Nav bars and page
  sticky headers come into scope; the desktop sidebar is excluded **by measurement** (0 px²
  overlap — nothing is painted under it). The property is then **applied to the whole admitted
  set** — the phone dock, Home's shelf header and the signed-out landing nav — with the sticky
  case checked by a second notion (_pinned_) because the overlap figure cannot read a child of the
  scroller (§8, ADR-0008 addendum). Envelope, fallback and opt-outs unchanged.
- **v3 (2026-10-15)** — glass tier (§2 Surface materials) with the measured envelope, allow-list
  and three opt-out axes; the ambient backdrop + scrim contrast contract; the vinyl motion
  vocabulary (§6); the bounded glassmorphism rule replacing the blanket ban (§7); the T28
  allow-list ratchet and the contrast/geometry pins (§8); §9 specifications. Fixes a v2 claim
  that went stale: vinyl mode is **on by default** (`full`), not opt-in.
- **v2** — warm-charcoal surface ladder 0–4, single amber accent, no glassmorphism, the audited
  AA contrast rules including the documented Surface-3 residual, and the `design-enforcement`
  ratchets.
- **v1** — initial system.
