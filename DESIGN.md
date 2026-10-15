# Design System: Resonance (Audiophile Client)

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

### Vinyl Mode (Full Player, opt-in)

- **Default off** (Settings → Playback → "Vinyl mode", persisted as `resonance.vinyl_mode`; only `'true'` enables): the full player keeps the plain square artwork exactly as designed.
- **When on**: the stage shows the sleeve at 65% width with the record beside it (55% disc, 20% overlap tucked behind the sleeve). The disc carries repeating-radial grooves, a centre label tinted from the extracted ambient cover colour, and a spindle hole — decorative only (`aria-hidden`), purely CSS.
- **Motion**: the disc turns (6s linear loop) only while a track is actually playing _and_ the OS allows motion; paused or reduced = static. Reduced motion is cut twice: the JS gate (`prefersReducedMotion()`, shared with the crossfade) keeps the `.vinyl-spinning` class off, and `.vinyl-disc { animation: none }` under `@media (prefers-reduced-motion: reduce)` backs it up.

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
  item. Surface-1 fill + 1px hairline + soft `--shadow-lg` — no glassmorphism. _Evidence:
  floating pill navs on four of the ten reference sites (decision 11, confirmed 2026-09-27);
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

---

## 7. Anti-Patterns & Banned AI Clichés

- **NO Pure Black (`#000000`)**: Use `#141210` charcoal to preserve OLED texture.
- **NO AI Neon / Purple Gradients**: Strictly amber, coral, and studio teal on warm charcoal.
- **NO Fake Glassmorphism**: Remove all `backdrop-filter` on opaque dark divs.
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
- **`raw-error-audit.test.ts`** (ticket 05) + ESLint `redact/no-raw-error-text` cover the
  "no raw error text" rule; **`contrast.test.ts`** pins the focus/outline system (one
  drawn outline, no box-shadow rings on buttons, the login bridge's hex fills gone).
- **Reported, not failed** (deliberate exemptions): dynamic two-state inline styles
  (colour ternaries in `FilterPills`/`+page`/`genres`), `animate-spin` on decorative refresh icons
  and `VirtualList`'s prop-derived margin.
