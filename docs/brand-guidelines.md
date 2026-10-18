# Resonance Brand Guidelines v2.0

> Last updated: 2026-09-27
> Status: Active
> **Source of truth:** `DESIGN.md` (design system) + `src/design-tokens.css` (token values).
> This document is the human-readable brand summary of those two files. If they ever
> disagree with each other, `src/design-tokens.css` wins for values and `DESIGN.md` wins
> for intent.
>
> v2.0 rewrites v1.0 (2026-09-15), which had drifted: it specified Playfair Display /
> Inter / gold `#c9982e` / a glassmorphic surface system — none of which exist in the
> codebase. Values below were verified against `src/design-tokens.css` and the evidence
> review in `docs/design-references/` — the 2026-09 web-gallery census, now archived under
> `extracted/web-galleries/` (see `decisions.md` rows 1–15).

## Quick Reference

| Element         | Value                                                    |
| --------------- | -------------------------------------------------------- |
| Primary Color   | Tube Amber `#e8a43a`                                     |
| Secondary Color | Soft Coral `#e07a5f`                                     |
| Utility Color   | Studio Teal `#5b9a8b`                                    |
| Display Font    | Instrument Serif (italic, normal weight)                 |
| Body Font       | DM Sans                                                  |
| Mono Font       | JetBrains Mono (metadata, durations, readouts)           |
| Canvas          | Warm charcoal `#141210` (zero pure black)                |
| Card Definition | 1px hairline + surface step (no shadow, no lift)         |
| Voice           | Warm, Curated, Intimate, Knowledgeable                   |
| Aesthetic       | Dark, warm, analog hi-fi — quiet luxury, editorial serif |

---

## 1. Color Palette

### Surface Ladder (warm charcoals)

| Token     | Hex       | Usage                                   |
| --------- | --------- | --------------------------------------- |
| Surface 0 | `#141210` | Canvas / viewport background            |
| Surface 1 | `#1c1a17` | Sidebar, bottom nav, player panels      |
| Surface 2 | `#252220` | Cards, inputs, inset containers         |
| Surface 3 | `#2e2a26` | Floating overlays, toasts, active menus |
| Surface 4 | `#373229` | Hover / pressed states                  |

The ladder stops at Surface 4 (`--color-surface-0…4`); there is no Surface 5/6.
Pressed depth comes from the `.btn` transform, not a sixth surface step.

Rules: no pure black (`#000000`), no cold slate/blue, no neon glow. Elevation is expressed
as a **step up the surface ladder plus a hairline**, never as a heavy shadow.

### Accents

| Name        | Hex       | Semantic role                                                    |
| ----------- | --------- | ---------------------------------------------------------------- |
| Tube Amber  | `#e8a43a` | Primary: play CTA, active nav, seek progress, focus rings        |
| Soft Coral  | `#e07a5f` | Secondary: star/favorite, notification dots, live badge pings    |
| Studio Teal | `#5b9a8b` | Utility: Hi-Res badges (`FLAC 24-bit`), download-complete states |

**One amber action per screen.** Amber is a state colour, not decoration — this matches
the single-primary pattern observed on 100/100 sampled pages at 21st.dev and the
solid-pill/text-link pairing on aicss.dev (16/16).

### Text

| Token          | Value     | Usage                                                          |
| -------------- | --------- | -------------------------------------------------------------- |
| Text Primary   | `#f0ede8` | Headings, body, track titles                                   |
| Text Secondary | `#9a9490` | Artist names, tab labels                                       |
| Text Tertiary  | `#95908b` | Album titles in rows, subtitles (AA ≥4.5:1 on Canvas–S3)       |
| Text Muted     | `#8f8a85` | Quiet meta (paired with mono) (AA on Canvas/S1/S2, ≥3:1 on S3) |
| Text Disabled  | `#5a5550` | Disabled controls only                                         |

### Borders & Focus

| Token                      | Value                    | Usage                         |
| -------------------------- | ------------------------ | ----------------------------- |
| `--border`                 | `rgba(255,255,255,0.08)` | Default hairlines             |
| `--border-subtle`          | `rgba(255,255,255,0.05)` | Row dividers                  |
| `--album-card-border`      | `rgba(255,255,255,0.06)` | Card rest state (hover: 0.12) |
| `:focus-visible` (outline) | 2px amber, 2px offset    | Focus ring on everything      |

Focus is never removed. Three of the ten sites in the 2026-09 gallery sample ship `outline: none`
or a transparent ring (21st.dev, godly.design, undraw.co); Resonance does not.

### Semantic (supporting)

Success `#22c55e` · Warning `#eab308` · Error `#ef4444` · Info `#3b82f6` — used only in
toast/status context, never as brand accents.

### Accessibility

- Body text on Surface 0 must clear **4.5:1**; large display type ≥ 3:1.
- Interactive states clear **3:1** against adjacent colours.
- All controls are keyboard reachable with a visible ring; skip-to-content link present;
  `prefers-reduced-motion` honoured globally.

---

## 2. Typography

### Font Stack (from `src/design-tokens.css`)

```css
--font-display: 'Instrument Serif', Georgia, 'Times New Roman', serif;
--font-heading: 'Instrument Serif', Georgia, serif;
--font-sans: 'DM Sans', -apple-system, BlinkMacSystemFont, system-ui, sans-serif;
--font-mono: 'JetBrains Mono', 'SF Mono', 'Fira Code', monospace;
```

Fonts load once from the app itself: `src/app.css` imports `./fonts.css`, which
`@font-face`-es the self-hosted WOFF2 files under `static/fonts/` (DM Sans,
Instrument Serif, JetBrains Mono at `400;500`). No Google Fonts request, no
`<link rel=preconnect>` — the Tauri CSP (`style-src 'self'`) permits exactly
this, and `csp.test.ts` fails the build if a remote font import ever returns
(see DESIGN.md §3 "Font loading").

### Roles & Scale

| Role          | Font             | Size                                   | Weight       | Notes                            |
| ------------- | ---------------- | -------------------------------------- | ------------ | -------------------------------- |
| Page title    | Instrument Serif | `clamp(1.75rem, 3.5vw, 2.75rem)`       | 400 (italic) | Tracking `-0.02em`, leading 1.15 |
| Section head  | Instrument Serif | `.heading-2` (~22–30px)                | 400 (italic) | Via `Heading` / `SectionHeader`  |
| Body / UI     | DM Sans          | 15px (`.text-base`), rows/actions 14px | 400 / 500    | Body copy floor **14px**         |
| Meta / labels | JetBrains Mono   | 12px (`.meta`), tracking `0.06em`      | 400          | Durations, indices, bitrates     |

Rules:

- **Normal weights carry the hierarchy.** No 700+ headings; 600 only for interactive
  labels. Evidence: curated.design ships its h1 as serif 36px/w100 (100/100 sampled
  pages); bold display type appeared on exactly one of the ten sampled gallery sites.
- Uppercase micro-labels get **positive** tracking (`0.06–0.09em`) — mono metadata and
  eyebrow labels.
- `font-variant-numeric: tabular-nums` on every numeric readout (`.meta`, `.font-mono-num`).
- Do not substitute Inter (DESIGN.md §7 bans it) or any display weight ≥700.

---

## 3. Logo Usage

The mark is one shape in two forms: an amber tile (`#e8a43a`, `rx` 8/32) with a dark play glyph
(`#141210`).

- **Component** — `src/lib/components/Common/BrandMark.svelte` (`size` prop, default 24). Used in
  the landing nav and the login header, always beside the Instrument Serif wordmark. It is
  decorative (`aria-hidden`): the wordmark carries the accessible name.
- **Favicon** — `static/mark.svg`, the same geometry in solid hex (a standalone SVG has no access
  to the CSS custom properties, so the component's `var(--…)` fills become literals). Keep the
  `d` path in sync with the component — the copy test asserts they match.

- Minimum clear space = height of the logo mark.
- Minimum digital width: icon 24px.
- Don't rotate, skew, recolour outside the palette, add shadows/gradients, or crop.
- Do not invent a wordmark: the logotype is the Instrument Serif "Resonance" set in `text-primary`.

---

## 4. Voice & Tone

### Brand Personality

| Trait             | Description                                  |
| ----------------- | -------------------------------------------- |
| **Warm**          | Inviting, like a favorite record shop        |
| **Curated**       | Thoughtful selections, not algorithmic noise |
| **Intimate**      | Personal connection to music, not clinical   |
| **Knowledgeable** | Deep music literacy without pretension       |

### Voice Chart

| Trait         | We Are                | We Are Not                |
| ------------- | --------------------- | ------------------------- |
| Warm          | Friendly, inviting    | Saccharine, overly casual |
| Curated       | Thoughtful, selective | Elitist, gatekeeping      |
| Intimate      | Personal, connected   | Voyeuristic, invasive     |
| Knowledgeable | Passionate, well-read | Pedantic, show-off        |

### Tone by Context

| Context     | Tone                   | Example                                        |
| ----------- | ---------------------- | ---------------------------------------------- |
| Now Playing | Celebratory, personal  | "Now playing: OK Computer"                     |
| Library     | Organized, calm        | "Your collection, your way"                    |
| Search      | Helpful, direct        | "Found 3 albums by Radiohead"                  |
| Error       | Calm, solution-focused | "Couldn't load. Check your connection."        |
| Success     | Brief, warm            | "Added to library"                             |
| Onboarding  | Welcoming, simple      | "Welcome to Resonance. Let's find your music." |

### Prohibited Terms

| Avoid         | Reason                                             |
| ------------- | -------------------------------------------------- |
| Stream        | Use "play" instead — we're not a streaming service |
| Algorithm     | Use "suggestions" or "picks"                       |
| Content       | Use "music" or "tracks"                            |
| User          | Use "listener" or "you"                            |
| Dashboard     | Use "library" or "collection"                      |
| Seamless      | Overused, meaningless                              |
| Revolutionary | Overused, empty                                    |
| Best-in-class | Vague claim                                        |

---

## 5. Messaging

### Mission

Resonance puts your music library first — private, fast, and beautiful, without the noise.

### Vision

A world where your music collection belongs to you, not to an algorithm.

### Value Proposition

For music listeners who value privacy and control,
Resonance is a self-hosted music client
that plays your library without compromise.
Unlike commercial streaming apps,
we never track, profile, or monetize your listening.

### Positioning

Resonance is the music client for listeners who want full ownership of their library because their collection is personal, not a product.

### Key Messages

| Message                 | Audience Need | Proof Point                                  |
| ----------------------- | ------------- | -------------------------------------------- |
| Your music, your server | Privacy       | Self-hosted, no telemetry                    |
| Beautiful by default    | Aesthetics    | Warm charcoal + hairline UI, album-art focus |
| Fast and light          | Performance   | Tauri 2 + Rust, <50MB                        |
| Works offline           | Reliability   | SQLite cache, offline playback               |

### Resolved Contradictions

The audit behind v2.0 found three places where the **copy** disagreed with the
**product**. All three were messaging failures rather than feature gaps, so they
are settled here rather than in a ticket — and the first two can no longer recur
structurally.

| #   | Contradiction                                                                                                                                                                                                      | Resolution                                                                                                                                                                                                                                                                                                                                                                                                                        | Enforced by                                                                                      |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------ |
| 1   | **Opus was advertised while the engine has no Opus decoder.** The brand says "honest"; the landing page said otherwise, and a power user with an Opus library hit a hard failure the copy had promised would work. | The advertised format list is **derived, never written**: `formatBadges()` / `formatProse()` render `ADVERTISED_CODECS` from `src/lib/services/formats.ts`, and that list carries only codecs the engine itself claims. Opus is deliberately absent, and an Opus library still plays — via the server-transcode retry an undecodable track triggers.                                                                              | `src/lib/services/formats.ts` + `formats.test.ts` (pins the membership _and_ the Opus exclusion) |
| 2   | **"Apple Music-level polish" as a project goal, printable where a reader takes it as a measured claim.** Apple Music is named in the recon as a canon; a _latency_ claim is not a canon.                           | Canon and claim are separated by audience. MD Vinyl and Apple Music are the **design canon** — an internal source of truth about craft, cited by ADR-0007/ADR-0008 and `docs/design-references/`. They are **not** a comparison: no user-facing surface names a commercial product or claims parity with one, and where performance is described it is a _number beside the eval baseline_ in `docs/eval.md`, never an adjective. | ADR-0007, ADR-0008, `docs/design-references/`; the guards in `docs-claims.test.ts`               |
| 3   | **An unsigned binary offered to an audience that self-hosts precisely because it distrusts hidden behaviour.** Trust was implied where it had not been earned.                                                     | Say it where the decision is made, and name the one check that exists. Onboarding states _pre-1.0 beta · unsigned builds · verify `SHA256SUMS.txt`_; `README.md` says the artifacts are **unsigned**; `RELEASE.md` marks signing and the updater **not enabled**; and `scripts/verify-release.sh` states what it **does not prove** — a checksum shows the download matches the published bytes, not who published them.          | the login-page test, `docs-claims.test.ts`, `RELEASE.md`                                         |

**The rules, in the shortest form that generalises:**

1. **Never advertise a codec the engine does not claim.** If a codec needs the
   server, that belongs in help text — never in the feature list.
2. **The canon is not a claim.** Reference products may shape the design and are
   cited in ADRs; user-facing copy describes Resonance on its own terms.
3. **Where the product is weak, copy is the first thing that says so.** A limit
   that cannot be overcome — unsigned artifacts, an unmeasurable number — sits
   next to the promise it qualifies, not in a footnote.

---

## 6. Imagery

### Photography Style

- **Lighting:** Warm, low-key, moody — think vinyl shops, late-night listening
- **Subjects:** Album art, record players, headphones, listening environments
- **Color treatment:** Warm tones, desaturated shadows, amber highlights
- **Composition:** Intimate close-ups, negative space, editorial framing

### Album Art Treatment

- Display at native resolution; no filters or colour overlays
- Rounded corners: **12px** in grids (`--artwork-radius`), **16px** hero/now-playing
  (`--artwork-radius-hero`)
- Hover: inner artwork scales `1.04` inside an `overflow-hidden` frame; the card's
  **hairline brightens** (0.06 → 0.12) — no lift, no drop shadow
- Hover play affordance: solid amber circle with charcoal glyph (no frosted glass)

### Illustrations

- Style: Minimal, warm, editorial; amber/coral silhouette on charcoal
- Line weight: 1.5px consistent stroke; corners: 4px rounded

### Icons

- Library: Lucide, outline only, 1.5–2px stroke (DESIGN.md allows 1.8–2.2)
- Colour: text-secondary at rest, amber when active — never emoji as UI icons

---

## 7. Surface & Elevation System

_(Replaces v1.0's "Glassmorphic System". **v3 note:** `DESIGN.md` §2 now carries a bounded
glass tier for **overlay surfaces only** — the nav/sidebar/player surfaces in the table below are
unchanged, and blur never touches the content plane. See `DESIGN.md` §2 "Surface materials" and
ADR-0008.)_

| Layer   | Treatment                                            | Usage                   |
| ------- | ---------------------------------------------------- | ----------------------- |
| Layer 0 | Surface 0, flat                                      | Page background         |
| Layer 1 | Surface 1 + hairline `--border`                      | Sidebar, nav, player    |
| Layer 2 | Transparent/Surface 2 + `--album-card-border` (0.06) | Cards, tiles            |
| Layer 3 | Surface 3 + `--shadow-md`                            | Menus, popovers, sheets |
| Layer 4 | Surface 3 + `--shadow-lg`/`xl`                       | Toasts, modals          |

- **Shadow scale is soft and overlay-only:** two layers at 4–8% alpha
  (`--shadow-sm` 6%/4%, `md` 7%/6%, `lg` 8%/7%, `xl` 8%/8%). Cards never carry shadows.
- Cards gain presence from **surface step + hairline + type**, per the reference census
  (amicro 78/78, godly 100/100, threeui hairline hits, transitions.dev shadows at 4%/6%).
- Focus ring: the `:focus-visible` rule in `src/app.css` — 2px amber `outline` with a 2px
  offset (the canvas gap reads the same as a shadow ring). An earlier `--focus-ring`
  box-shadow token was deleted as unused: inline `box-shadow`s on amber buttons would
  have overridden a shadow-based ring, an outline never collides with them.

---

## 8. Design Components

### Buttons

| Type      | Background             | Text                          | Radius    |
| --------- | ---------------------- | ----------------------------- | --------- |
| Primary   | Amber `#e8a43a`        | Surface 0 `#141210`           | Full pill |
| Secondary | Transparent + hairline | `text-primary`                | Full pill |
| Ghost     | Transparent            | text-secondary                | Full pill |
| Danger    | Error `#ef4444`        | `text-primary` on danger fill | Full pill |

All four variants inherit `border-radius: 9999px` from `.btn` (`src/app.css`); none
overrides it.

- Tactile press: `translateY(1px) scale(0.98)` over **140ms** (`--transition-fast`);
  no hover-lift on cards.
- Primary actions include a subtle top inner highlight
  (`inset 0 1px 0 rgba(255,255,255,0.25)`).

### Cards (album, artist, tile)

| Property      | Value                                                              |
| ------------- | ------------------------------------------------------------------ |
| Background    | Transparent (canvas) or Surface 2                                  |
| Border        | 1px `--album-card-border` (`rgba(255,255,255,0.06)`)               |
| Border Radius | 12px (`--album-card-radius`)                                       |
| Shadow        | **none**                                                           |
| Hover         | Border → 0.12, fill → `--album-card-bg-hover`, artwork scales 1.04 |
| Focus         | 2px amber ring, 2px offset (`:focus-visible`)                      |

### Track Rows

- Grid: index / title + artist / album / duration / heart
- Hover: `rgba(255,255,255,0.04)` fill, index swaps to play arrow
- Playing: amber 3-bar VU indicator, title in amber
- Index + duration set in `.meta` (JetBrains Mono 12px, `+0.06em`, tabular)

### Inputs & Search

- Pill container, Surface 2 fill, 1px `--border`
- Focus: amber hairline + warm ring (`rgba(232,164,58,0.2)`), no floating labels

### Spacing

Spacing uses **Tailwind's default scale** (`gap-*`, `p-*`, `space-y-*`, `mt-*`).
The custom `--space-*` token set was removed as unused (DESIGN.md §8, ticket 27) —
there are no spacing variables in `src/design-tokens.css` to reference.

### Border Radius

| Element          | Radius | Token                   |
| ---------------- | ------ | ----------------------- |
| Buttons (pill)   | 9999px | `--radius-full`         |
| Inputs           | 8px    | `--radius-lg`           |
| Cards / tiles    | 12px   | `--album-card-radius`   |
| Album art (grid) | 12px   | `--artwork-radius`      |
| Album art (hero) | 16px   | `--artwork-radius-hero` |
| Modals / sheets  | 16px   | `--radius-2xl`          |
| Pills / tags     | 9999px | `--radius-full`         |

### Section Headers

Label + quiet mono count + optional trailing action (`SectionHeader.svelte`) — pattern
observed on aicss.dev ("N components", 16/16) and 21st.dev/skiper-ui section rows.

---

## 9. Consistency Checklist

### Visual

- [ ] Only palette colours used; amber reserved for state/primary action
- [ ] Warm surface charcoals for backgrounds (no `#000000`, no cold grey)
- [ ] Instrument Serif for display/headings, DM Sans for UI, JetBrains Mono for meta
- [ ] No 700+ heading weights; no Inter; no blur outside the `DESIGN.md` §2 allow-list (overlays only — never the content plane)
- [ ] Cards: hairline + surface step, 12px radius, **no shadow, no hover-lift**
- [ ] Body text ≥ 14px; meta 12px mono with `+0.06em` tracking
- [ ] Album art unmodified (12px grid / 16px hero radius only)

### Accessibility

- [ ] Visible `:focus-visible` amber ring on every control
- [ ] Skip-to-content link present
- [ ] Text contrast ≥ 4.5:1 on Surface 0
- [ ] `prefers-reduced-motion` respected (no autoplaying decorative motion)
- [ ] Icon-only controls have accessible names

### Voice

- [ ] Warm, not saccharine · Curated, not elitist
- [ ] Music terminology (not "content" or "stream"); "listener" not "user"
- [ ] No prohibited terms

---

## 10. Asset Organization

### Directory Structure

```
DESIGN.md                         # Design system — intent & rules
src/
├── design-tokens.css             # Token definitions (source of truth for values)
├── app.css                       # Global styles, font imports, utilities (.meta, .heading)
└── lib/
    └── components/               # UI components consume tokens

docs/
├── brand-guidelines.md           # This file (human summary)
├── design-references/            # Evidence package + decisions (set B canon; set A archived)
├── adr/                          # Architecture decision records
└── agents/                       # Agent documentation
```

### Naming Conventions

- Token files: `design-tokens.css`
- Component files: PascalCase (`AlbumCard.svelte`)
- Route files: lowercase (`+page.svelte`)
- Test files: `*.test.ts`, `*.test.svelte`

---

## Changelog

| Version | Date       | Changes                                                                                                                                                                                                                                                                                         |
| ------- | ---------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1.0     | 2026-09-15 | Initial brand guidelines — dark editorial, glassmorphic, gold/amber identity (superseded)                                                                                                                                                                                                       |
| 3.0     | 2026-10-15 | `DESIGN.md` **v3**: bounded glass tier for overlay surfaces (measured envelope, allow-list, three opt-out axes) + ambient backdrop/scrim; §7's blanket ban became the bounded rule. Brand surfaces below unchanged — no blur on the content plane                                               |
| 2.0     | 2026-09-27 | Realigned to `DESIGN.md` + `src/design-tokens.css`: Instrument Serif/DM Sans/JetBrains Mono, amber `#e8a43a`, hairline elevation (glass removed), 12/16px art radii, evidence-backed card & type rules from `docs/design-references/`                                                           |
| 2.1     | 2026-10-18 | §5 gains **Resolved Contradictions**: the audit's three copy-vs-product disagreements (advertised Opus; "Apple Music-level" as a printable goal; an unsigned binary sold to a distrust-driven audience) settled in writing, with the rule that generalises and the mechanism that enforces each |
