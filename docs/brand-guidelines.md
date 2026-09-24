# Resonance Brand Guidelines v1.0

> Last updated: 2026-09-15
> Status: Active

## Quick Reference

| Element         | Value                                         |
| --------------- | --------------------------------------------- |
| Primary Color   | Gold `#c9982e`                                |
| Secondary Color | Amber `#d4a853`                               |
| Display Font    | Playfair Display                              |
| Body Font       | Inter                                         |
| Voice           | Warm, Curated, Intimate                       |
| Aesthetic       | Dark editorial, glassmorphic, vinyl collector |

---

## 1. Color Palette

### Primary Colors

| Name       | Hex     | RGB             | Usage                                  |
| ---------- | ------- | --------------- | -------------------------------------- |
| Gold       | #c9982e | rgb(201,152,46) | CTAs, active states, accent highlights |
| Gold Dark  | #b8891f | rgb(184,137,31) | Hover states, emphasis                 |
| Gold Light | #d4a853 | rgb(212,168,83) | Light accent, progress fills           |

### Secondary Colors

| Name   | Hex     | RGB             | Usage                              |
| ------ | ------- | --------------- | ---------------------------------- |
| Amber  | #e8b84a | rgb(232,184,74) | Warm highlights, secondary actions |
| Copper | #c27840 | rgb(194,120,64) | Tertiary accent, warmth            |

### Surface Palette (Warm Blacks)

| Name      | Hex     | Usage                     |
| --------- | ------- | ------------------------- |
| Surface 0 | #0a0806 | Page background           |
| Surface 1 | #12100e | Sidebar, primary surfaces |
| Surface 2 | #1a1714 | Cards, elevated surfaces  |
| Surface 3 | #221f1b | Modals, dropdowns         |
| Surface 4 | #2b2722 | Hover states              |
| Surface 5 | #342f29 | Active states             |
| Surface 6 | #3d3730 | Borders, dividers         |

### Text Colors

| Name           | Value                  | Usage            |
| -------------- | ---------------------- | ---------------- |
| Text Primary   | rgba(255,255,255,0.92) | Headings, body   |
| Text Secondary | rgba(255,255,255,0.55) | Captions, labels |
| Text Tertiary  | rgba(255,255,255,0.35) | Placeholders     |
| Text Muted     | rgba(255,255,255,0.25) | Disabled         |

### Semantic Colors

| State   | Hex     | Usage                  |
| ------- | ------- | ---------------------- |
| Success | #22c55e | Play, positive actions |
| Warning | #eab308 | Cautions, pending      |
| Error   | #ef4444 | Destructive, errors    |
| Info    | #3b82f6 | Informational          |

### Accessibility

- Text on Surface 0: 15.8:1 contrast ratio (AAA)
- Gold on Surface 0: 6.2:1 contrast ratio (AA)
- All interactive elements meet WCAG 2.2 AA standards

---

## 2. Typography

### Font Stack

```css
--font-display: 'Playfair Display', Georgia, 'Times New Roman', serif;
--font-heading: 'Playfair Display', Georgia, serif;
--font-sans: 'Inter', -apple-system, BlinkMacSystemFont, system-ui, sans-serif;
--font-mono: 'SF Mono', 'Fira Code', monospace;
```

### Type Scale

| Element    | Size (Desktop) | Size (Mobile) | Weight | Line Height |
| ---------- | -------------- | ------------- | ------ | ----------- |
| Display    | 60px           | 36px          | 700    | 1.1         |
| H1         | 48px           | 32px          | 700    | 1.2         |
| H2         | 36px           | 28px          | 600    | 1.25        |
| H3         | 28px           | 24px          | 600    | 1.3         |
| H4         | 24px           | 20px          | 600    | 1.35        |
| Body Large | 18px           | 18px          | 400    | 1.6         |
| Body       | 15px           | 15px          | 400    | 1.5         |
| Small      | 13px           | 13px          | 400    | 1.5         |
| Caption    | 12px           | 12px          | 400    | 1.4         |

### Font Loading

```html
<link rel="preconnect" href="https://fonts.googleapis.com" />
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin />
<link
  href="https://fonts.googleapis.com/css2?family=Playfair+Display:wght@400;500;600;700;800;900&family=Inter:wght@300;400;500;600;700&display=swap"
  rel="stylesheet"
/>
```

### Pairing Rationale

- **Playfair Display**: High-contrast serif with editorial character. Evokes vinyl sleeves, music journalism, curated collections.
- **Inter**: Clean, legible sans-serif for body text. Neutral enough to let the serif headlines dominate.

---

## 3. Logo Usage

### Variants

| Variant         | File                     | Use Case               |
| --------------- | ------------------------ | ---------------------- |
| Full Horizontal | logo-full-horizontal.svg | Headers, documents     |
| Stacked         | logo-stacked.svg         | Square spaces, social  |
| Icon Only       | logo-icon.svg            | Favicons, app icons    |
| Monochrome      | logo-mono.svg            | Limited color contexts |

### Clear Space

Minimum clear space = height of the logo mark.

```
    ┌─────────────────────────────┐
    │           [x]               │
    │   ┌───────────────────┐     │
    │   │                   │     │
[x] │   │    [LOGO]         │ [x] │
    │   │                   │     │
    │   └───────────────────┘     │
    │           [x]               │
    └─────────────────────────────┘
```

### Minimum Size

| Context             | Minimum Width |
| ------------------- | ------------- |
| Digital - Full Logo | 120px         |
| Digital - Icon      | 24px          |
| Print - Full Logo   | 35mm          |
| Print - Icon        | 10mm          |

### Don'ts

- Don't rotate or skew the logo
- Don't change colors outside approved palette
- Don't add shadows, gradients, or effects
- Don't crop or modify proportions
- Don't place on busy backgrounds without sufficient contrast
- Don't use the gold accent on dark backgrounds without a light border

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

| Message                 | Audience Need | Proof Point                      |
| ----------------------- | ------------- | -------------------------------- |
| Your music, your server | Privacy       | Self-hosted, no telemetry        |
| Beautiful by default    | Aesthetics    | Glassmorphic UI, album art focus |
| Fast and light          | Performance   | Tauri 2 + Rust, <50MB            |
| Works offline           | Reliability   | SQLite cache, offline playback   |

---

## 6. Imagery

### Photography Style

- **Lighting:** Warm, low-key, moody — think vinyl shops, late-night listening
- **Subjects:** Album art, record players, headphones, listening environments
- **Color treatment:** Warm tones, desaturated shadows, gold highlights
- **Composition:** Intimate close-ups, negative space, editorial framing

### Album Art Treatment

- Display at native resolution when possible
- Rounded corners: 8px (cards), 12px (now playing)
- Subtle shadow on hover
- No filters or overlays on album art

### Illustrations

- Style: Minimal, warm, editorial
- Colors: Gold/amber accent on dark surfaces
- Line weight: 1.5px consistent stroke
- Corners: 4px rounded

### Icons

- Style: Outlined, 24px base grid
- Stroke: 1.5px consistent
- Corner radius: 2px
- Fill: None (outline only)
- Color: Text secondary, gold for active states

---

## 7. Glassmorphic System

### Surface Layers

| Layer       | Background          | Blur                      | Usage                    |
| ----------- | ------------------- | ------------------------- | ------------------------ |
| Base        | Surface 0           | None                      | Page background          |
| Glass Light | rgba(18,16,14,0.6)  | blur(20px) saturate(150%) | Sidebar, cards           |
| Glass Heavy | rgba(18,16,14,0.8)  | blur(40px) saturate(180%) | Player, modals           |
| Glass Solid | rgba(18,16,14,0.92) | blur(40px) saturate(180%) | Bottom nav, fixed panels |

### Border Treatment

| Layer   | Border                | Usage                         |
| ------- | --------------------- | ----------------------------- |
| Subtle  | rgba(201,152,46,0.05) | Cards at rest                 |
| Default | rgba(201,152,46,0.08) | Cards hover, inputs           |
| Strong  | rgba(201,152,46,0.15) | Focused inputs, active states |
| Focus   | Gold (#c9982e)        | Focus rings                   |

### Depth Hierarchy

```
Layer 0: Page background (Surface 0)
Layer 1: Sidebar, main content (Glass Light)
Layer 2: Cards, dropdowns (Glass Light + border)
Layer 3: Modals, player (Glass Heavy)
Layer 4: Tooltips, popovers (Glass Solid)
Layer 5: Toasts, notifications (Glass Solid + gold accent border)
```

### CSS Classes

```css
.glass {
  backdrop-filter: blur(40px) saturate(180%);
  -webkit-backdrop-filter: blur(40px) saturate(180%);
  background: var(--glass-bg-heavy);
  border: 1px solid var(--glass-border);
}

.glass-subtle {
  backdrop-filter: blur(20px) saturate(150%);
  -webkit-backdrop-filter: blur(20px) saturate(150%);
  background: var(--glass-bg);
  border: 1px solid var(--glass-border);
}
```

---

## 8. Design Components

### Buttons

| Type      | Background    | Text           | Border Radius    |
| --------- | ------------- | -------------- | ---------------- |
| Primary   | Gold #c9982e  | White          | 8px              |
| Secondary | Transparent   | Gold #c9982e   | 8px, gold border |
| Ghost     | Transparent   | Text Secondary | 8px              |
| Danger    | Error #ef4444 | White          | 8px              |

### Cards

| Property      | Value                         |
| ------------- | ----------------------------- |
| Background    | Glass Light                   |
| Border        | 1px solid var(--glass-border) |
| Border Radius | 12px                          |
| Padding       | 16px                          |
| Hover         | Border brightens, subtle lift |

### Inputs

| Property      | Value                          |
| ------------- | ------------------------------ |
| Background    | Surface 2                      |
| Border        | 1px solid var(--border)        |
| Border Radius | 8px                            |
| Focus Border  | Gold                           |
| Focus Ring    | 0 0 0 2px rgba(201,152,46,0.2) |

### Spacing Scale

| Token | Value | Usage            |
| ----- | ----- | ---------------- |
| xs    | 4px   | Tight spacing    |
| sm    | 8px   | Compact elements |
| md    | 16px  | Standard spacing |
| lg    | 24px  | Section spacing  |
| xl    | 32px  | Large gaps       |
| 2xl   | 48px  | Section dividers |

### Border Radius

| Element                 | Radius |
| ----------------------- | ------ |
| Buttons                 | 8px    |
| Cards                   | 12px   |
| Inputs                  | 8px    |
| Modals                  | 16px   |
| Album Art (card)        | 8px    |
| Album Art (now playing) | 12px   |
| Pills/Tags              | 9999px |

---

## 9. Consistency Checklist

### Visual

- [ ] Only palette colors used
- [ ] Gold accent for CTAs and active states
- [ ] Warm surface blacks for backgrounds
- [ ] Playfair Display for headings/display
- [ ] Inter for body text
- [ ] Glass effects applied consistently
- [ ] Album art unmodified
- [ ] Border radius matches component spec

### Voice

- [ ] Warm, not saccharine
- [ ] Curated, not elitist
- [ ] Music terminology (not "content" or "stream")
- [ ] "Listener" not "user"
- [ ] No prohibited terms

### Channel

- [ ] Error messages calm and helpful
- [ ] Success messages brief and warm
- [ ] Onboarding welcoming and simple
- [ ] Settings clear and direct

---

## 10. Asset Organization

### Directory Structure

```
docs/
├── brand-guidelines.md          # This file
├── adr/                         # Architecture decision records
└── agents/                      # Agent documentation

src/
├── design-tokens.css            # Token definitions (source of truth)
├── app.css                      # Global styles, font imports
└── lib/
    └── components/              # UI components consume tokens
```

### Naming Conventions

- Token files: `design-tokens.css`
- Component files: PascalCase (`AlbumCard.svelte`)
- Route files: lowercase (`+page.svelte`)
- Test files: `*.test.ts`, `*.test.svelte`

---

## Changelog

| Version | Date       | Changes                                                                      |
| ------- | ---------- | ---------------------------------------------------------------------------- |
| 1.0     | 2026-09-15 | Initial brand guidelines — dark editorial, glassmorphic, gold/amber identity |
