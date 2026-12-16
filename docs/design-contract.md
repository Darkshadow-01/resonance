# Resonance Design Contract — v1.0

Phase 1 output. This contract is the single source of truth for every visual change in
Phases 5–7. Components implement it; they do not re-interpret it.

Grounding: `docs/design-references/decisions.md` — rows 1–15, the measured decisions from the
2026-09 web-gallery census (archived in `extracted/web-galleries/`), now joined by rows 16+ from
the app-reference set — and `src/design-tokens.css` (the token layer that already exists). This
contract does not replace `DESIGN.md` — it selects _which_ of the existing tokens and rules
carry the new direction, and adds the physical-music grammar `DESIGN.md` §4 only sketches.

---

## 1. Three concept directions

### Concept A — "The Pressing" (object-first)

The record is the identity. A disc or sleeve appears on every surface: nav, shelves, rows,
landing. Grooves, labels, tonearms, spindle holes as recurring ornament.

- **Strength:** instantly unmistakable; strong emotional read; best fit for the "ritual" ask.
- **Weakness:** a music client is ~95% list-and-grid work. If the object is everywhere it
  stops being special and starts being decoration; risks reading as an MD Vinyl pastiche and
  fights dense libraries. Ornament competes with cover art (§5 forbids noise that competes
  with album art).
- **Verdict:** the _object_ is right, the _ubiquity_ is wrong.

### Concept B — "The Crate" (catalog-first)

Record-store crate and pressing-plant catalog. Editorial serif headings, mono track numbers
set like matrix codes, hairline rules, index/count motifs, amber as the single warm signal.
Calm, typographic, fast to scan. The physical object is deliberately withheld.

- **Strength:** matches what the product actually is (a large personal collection you browse);
  scales to 10,000 albums; already 70% built (serif display, mono meta, hairlines, amber tint
  ramp all ship today); least likely to age.
- **Weakness:** on its own it is a handsome catalog, not a _listening_ product — emotionally
  flat at the moment that matters most (playback).

### Concept C — "The Listening Room" (atmosphere-first)

Warm charcoal room, light derived from the album you are playing, deep focus on the player,
everything else receding. Ambient colour, soft depth, calm motion.

- **Strength:** the warm/premium emotional target; makes artwork the hero.
- **Weakness:** as a _system_ it collapses into exactly the thing the brief bans — dark shell
  - coloured glow = the generic AI dashboard. Ambient light has no meaning in a list.

### Selected direction — **"The Crate, lit"**

**Concept B is the system. Concept A supplies exactly one object. Concept C supplies exactly
one room.**

The rule that makes it Resonance:

> **The catalog is dry. The record is the only thing that gets to be physical. The room only
> lights up when you press play.**

Concretely:

| Surface                          | Treatment                                                       |
| -------------------------------- | --------------------------------------------------------------- |
| Landing, Browse, Search, shelves | Crate: typographic, hairline, no glow, no ornament              |
| Now Playing (`/now-playing`)     | The record: sleeve + grooved disc + label, ambient from artwork |
| Everywhere else                  | Flat, warm, quiet                                               |

Why this is uniquely Resonance: it makes **state** carry the emotion rather than decoration.
Browsing feels like handling a catalog — fast, dry, respectful of your time. Pressing play is
a _state change you can see_: the room warms, the sleeve opens, the disc turns. That contrast
only works if the rest of the product refuses to glow. It is also the only direction that
cannot degrade into a generic dark dashboard, because the dashboard surfaces are deliberately
the plainest thing in the product.

---

## 2. Five brand adjectives

**Warm · Tactile · Composed · Private · Precise**

(Working alternates rejected: "premium" — unverifiable claim; "playful" — a consequence of
§9, not an adjective to design to; "luxurious" — cliché.)

## 3. Design principles

1. **State is the decoration.** Motion and light communicate play/pause/loading/offline.
   Never ornament for its own sake.
2. **Album art is the only loud thing.** Everything around it is warm neutral.
3. **One warm signal.** Amber marks the single most important action or the current thing.
4. **Hairlines, not shadows.** Definition comes from 1px rules + a surface step.
5. **Type does the hierarchy.** Serif for voice, mono for data, sans for UI. No boxes to
   create importance that type can create.
6. **Every state exists.** Default, hover, active, focus-visible, disabled, loading, empty,
   error, offline — before a component is called done.
7. **Touch is a first-class pointer.** Nothing is hover-only.

## 4. Colour roles (existing tokens, roles fixed)

| Role                 | Token                                                | Use                                                   |
| -------------------- | ---------------------------------------------------- | ----------------------------------------------------- |
| Canvas               | `--bg` (`#141210`)                                   | page background, never text                           |
| Surface              | `--bg-surface`, `--bg-elevated`                      | panels, inputs, overlays                              |
| Primary text         | `--text-primary` (`#f0ede8`)                         | headings, titles                                      |
| Secondary / tertiary | `--text-secondary`/`-tertiary`/`-muted`              | body, metadata, hints — all ≥4.5:1 (verified)         |
| **Amber signal**     | `--accent` (`#e8a43a`)                               | one primary action per view; current track; seek fill |
| Amber tint ramp      | `--accent-tint{,-quiet,-border}`, `--accent-muted`   | active nav, current row — fills never tint            |
| Danger / warning     | `--error`, `--button-danger-*`, `--button-warning-*` | destructive + HTTP-confirm CTAs only                  |
| Ambient              | derived per track (artwork)                          | **`/now-playing` only**                               |

**Rejected:** purple/blue AI gradients as chrome, glassmorphism/backdrop-blur, neon, cold
blue-grey shell, any gradient used as a background behind text.

## 5. Typography scale

- **Display / headings:** `--font-display` (Instrument Serif), normal weight,
  `letter-spacing: --tracking-tighter`…`--tracking-tight`. Page titles 30–36px.
- **UI:** `--font-sans` (DM Sans). Body floor **14px** — no 13px tier (decision 10).
- **Data:** `--font-mono` (JetBrains Mono) at `--meta-size` 12px, `--meta-tracking` `0.06em`,
  **positive tracking only**. Track numbers, durations, counts, formats, status readouts.
- One scale: `--text-2xs … --text-6xl`. No ad-hoc sizes.

## 6. Spacing, radius, motion

- **Radius:** `--radius-sm … --radius-3xl` + `--radius-full`. Media `--artwork-radius` (12px),
  hero art `--artwork-radius-hero` (16px). Discs are `--radius-full`.
- **Spacing:** the existing Tailwind spacing scale; section rhythm `py-16 sm:py-24/28`.
- **Motion:** ONE scale — `--transition-duration-fast` 140ms / `-base` 180ms / `-slow` 260ms;
  ONE easing family — `--ease-out` `cubic-bezier(.22,1,.36,1)` (secondary `--ease-soft`).
  Press feedback 80ms. Nothing exceeds 300ms except the disc rotation and view reveals.

## 7. Surface hierarchy

`--bg` (canvas) → `--bg-surface` (panel) → `--bg-elevated` (input/overlay). Definition by
`1px` `--border-subtle`/`--border` + a surface step. Shadows **overlays only**
(`--shadow-md…xl`, ≤10% alpha).

## 8. Button vocabulary

`btn` + `btn-primary` (amber fill, `--button-primary-text` dark ink — never white on amber),
`btn-secondary` (hairline, surface step on hover), `btn-ghost`, `btn-danger`, `btn-warning`
(solid fills for HTTP confirm). Sizes `btn-sm`/`btn-lg`. **Exactly one `btn-primary` per view.**

## 9. Icon strategy

`@lucide/svelte`, `strokeWidth` 1.75 default / 1.5 in dense lists. Never emoji. Every icon
button carries an accessible name.

## 10. Album-art treatment

`Artwork.svelte`. Real cover when present; when absent, **warm neutral `--bg-elevated` +
letter/icon** — not a generated rainbow gradient. Art never receives a colour overlay except
the hover scrim (`showGradient`) and never sits behind text.

## 11. Vinyl / sleeve object rules

- **Where:** `/now-playing` (expanded) only. Optionally the mini-player thumbnail.
- **Composition:** sleeve (art) → disc (grooves + label + spindle hole) → optional tonearm.
- **Play state is physical:** disc rotates _only_ while playing; pause stops it dead.
- **Grooves:** concentric rings at low contrast — must read as a record at a glance, not a
  progress ring.
- **Label:** derives from artwork ambient colour; falls back to `--accent`.
- **Cost:** CSS gradients + one `transform` rotation. **No** `filter`, **no** blur, **no**
  `box-shadow` animation, **no** GPU-heavy continuous effects.
- **Reduced motion:** rotation off, transitions off, disc static — the composition still
  reads as a record.
- **Setting:** `vinyl mode` in Settings → Playback. **Default ON**, with "simplified" and
  "off" available (brief §7 requires the user be able to disable/simplify it).

## 12. Landing narrative

Hero (what it is + live fragment + CTA) → Listening ritual (browse → sleeve → play) →
Product promises → Product surfaces → Trust & privacy → Connection flow → Closing CTA.
No protocol jargon above the fold. No fabricated claims. Real product UI, not screenshots.

## 13. Player narrative

Mini-player ⇄ `/now-playing`. Expanding is the moment the room lights up: ambient from
artwork, record present, controls complete (seek, volume, speed, queue, lyrics, favorite).

## 14. Mobile rules

Breakpoint strategy: one reactive `viewport.isMobile` (`$derived`, ≤767px). Bottom nav carries
Home/Search/Browse/Playlists/Downloads/**Settings**. Touch targets ≥44px (`.touch-44`).
Composed at 390px — no horizontal scroll, no truncated primary actions.

## 15. Accessibility rules

Focus ring: `:focus-visible` 2px `--accent`, 2px offset — global, never removed. Roving
tabindex on tablists. Slider `aria-valuetext` + Home/End/PageUp/PageDown. One `h1` per route,
no heading-level skips. AA 4.5:1 body / 3:1 UI. `prefers-reduced-motion` honoured everywhere.
Screen-reader announcements for search, sync, playback, downloads.

## 16. Anti-generic rules

Banned: purple/blue AI gradients as chrome · glassmorphism/backdrop blur · floating card
soup · random blobs · decorative 3D · dashboard hero · stock SaaS illustration · neon ·
rounded-everything · constant motion · meaningless charts · "unlock/supercharge/seamless" copy
· unexplained protocol jargon · animation that blocks interaction · visual noise over art.

## 17. Do-not-use list

- Do not copy MD Vinyl / Apple Music / VinylPod UI or branding.
- Do not add a new font, colour, radius, duration or easing outside §4–§6.
- Do not introduce a shadow where a hairline + surface step will do.
- Do not add ambient colour outside `/now-playing`.
- Do not add a control that only appears on hover.
