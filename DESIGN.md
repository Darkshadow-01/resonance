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
- **Surface 4 / 5 (Active / Pressed Highlight)**: `#373229` / `#403A30` — Tactile pressed depth.

### Accents & Signatures

- **Tube Amber (`#E8A43A`)** — Primary brand signature. Vacuum tube filament warmth. Used for primary playback CTA, active navigation icons, seek bar progress, and focus rings.
- **Soft Coral (`#E07A5F`)** — Secondary emotional accent. Used for Star / Favorite indicators, notification dots, and live playback badge pings.
- **Studio Teal (`#5B9A8B`)** — Tertiary utility accent. Vintage tape deck VU meter balance. Used for Hi-Res audio badges (`FLAC 24-bit`) and offline download complete states.

### Typography & Content Tone

- **Linen Cream (`#F0EDE8`)** — Primary text, headings, track titles. High contrast against Surface 0 without glare.
- **Muted Warm Gray (`#9A9490`)** — Secondary text: artist names, tab labels, time displays.
- **Tertiary Gray (`#807A74`)** — Album titles in track rows, minor subtitles.
- **Muted Border (`rgba(255, 255, 255, 0.08)`)** — 1px physical hairline boundaries.
- **Subtle Border (`rgba(255, 255, 255, 0.04)`)** — Table row and divider lines.

---

## 3. Typographic Architecture

- **Display & Headings:** `Instrument Serif` (Italic + Regular)
  - Scale: `clamp(1.75rem, 3.5vw, 2.75rem)` for page titles and album headers.
  - Tracking: `-0.02em` tracking-tight.
  - Style: Italic accents for warm editorial presence. Minimum `leading-[1.15]` with `pb-1` descender clearance.
- **Body & Interface:** `DM Sans`
  - Scale: `text-sm` (13px/14px) for navigation and track rows, `text-base` (15px) for general copy.
  - Humanist geometric sans with open apertures for maximum legibility on high-DPI Android and Linux desktop displays.
- **Technical Readouts & Tabular Data:** `JetBrains Mono`
  - Enabled with `font-variant-numeric: tabular-nums`.
  - Used for elapsed/remaining track duration (`03:42`), bitrates (`942 kbps`), track indices (`01`), and keyboard shortcut keys (`⌘K`).

---

## 4. Component Stylings & Interaction Cycles

### Buttons

- **Play/Pause Hero Button**: Full pill, solid `--color-amber-400` background, `#141210` dark icon, subtle top inner highlight (`box-shadow: inset 0 1px 0 rgba(255,255,255,0.25)`).
- **Tactile Feedback**: On `:active`, applies `transform: translateY(1px) scale(0.98)` with mechanical spring easing (`120ms`).
- **Secondary Buttons**: Transparent background with 1px `var(--border-base)` border, transitioning to `var(--color-surface-3)` on hover.

### Cards (Album & Artist)

- **Geometry**: Aspect-square artwork with 12px corner radius (`--radius-lg`), surrounded by a subtle 1px border.
- **Hover Elevation**: Translates `translateY(-2px)` with warm ambient shadow (`0 8px 24px rgba(0,0,0,0.45)`). Inner artwork scales smoothly (`scale-[1.02]`) inside an `overflow-hidden` frame.
- **Content Alignment**: Title in `DM Sans` font-semibold, subtitle in `var(--text-tertiary)`. Never truncated without clean ellipsis.

### Track Rows

- **Layout**: Clear grid columns (Playback trigger / index, Title + Artist, Album, Tabular Duration, Favorite Heart).
- **Live State**: Actively playing track displays the 3-bar animated VU equalizer indicator in `--color-amber-400` with track title illuminated in amber.
- **Hover State**: Highlights row background with `var(--color-surface-2)`, swapping track index for a quick-play arrow.

### Search & Inputs

- **Container**: Fully rounded pill with `var(--color-surface-2)` background and 1px `var(--border-base)`.
- **Focus**: Amber hairline border (`#E8A43A`) with a subtle 3px warm ring (`rgba(232, 164, 58, 0.2)`).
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

- **Bottom Navigation Dock**: 4 focused destinations (`Home`, `Search`, `Playlists`, `Downloads`) with `env(safe-area-inset-bottom)` reserve.
- **Floating Mini-Player**: Pinned directly above bottom nav (`bottom: 3.75rem`), with tap-to-expand into the full-screen modal player sheet.
- **Touch Targets**: Guaranteed `>= 44px × 44px` physical tap targets with `touch-action: manipulation` to prevent 300ms double-tap zoom lag.

---

## 6. Motion Philosophy & Micro-Interactions

- **Spring Default**: `stiffness: 140, damping: 20` for physical, weighted response.
- **VU Equalizer Animation**: 3-bar staggered vertical bounce keyframes on the playing track.
- **Star Toggle Pop**: Scale bounce `1.0 → 1.35 → 0.95 → 1.0` on toggle.
- **Prefers-Reduced-Motion**: Mandatory suppression of all transform/height/scale animations for users requesting reduced motion.

---

## 7. Anti-Patterns & Banned AI Clichés

- **NO Pure Black (`#000000`)**: Use `#141210` charcoal to preserve OLED texture.
- **NO AI Neon / Purple Gradients**: Strictly amber, coral, and studio teal on warm charcoal.
- **NO Fake Glassmorphism**: Remove all `backdrop-filter` on opaque dark divs.
- **NO Inter Font**: Use `DM Sans` + `Instrument Serif` + `JetBrains Mono`.
- **NO Symmetrical 3-Card Columns**: Vary visual rhythm with asymmetric featured tiles.
- **NO Emojis as UI Icons**: Standardized Lucide audio icons with 1.8 to 2.2 stroke weight.
- **NO Generic Copy**: "Elevate your audio", "Next-gen player" banned; use direct, clean audio terminology (Track, Album, Artist, Queue, Sync).
