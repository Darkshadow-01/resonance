---
name: design-taste-frontend
description: "Anti-slop frontend skill for landing pages, portfolios, and redesigns. The agent reads the brief, infers the right design direction, and ships interfaces that do not look templated. Real design systems when applicable, audit-first on redesigns, strict pre-flight check."
---

# tasteskill: Anti-Slop Frontend Skill

> Landing pages, portfolios, and redesigns. Not dashboards, not data tables, not multi-step product UI.

> Every rule below is **contextual**. None of it fires automatically. First read the brief, then pull only what fits.

## 0. BRIEF INFERENCE (Read the Room Before Anything Else)

Before touching any code, understand what the project actually needs:

- **What is this?** — Music player, e-commerce, portfolio, SaaS tool, etc.
- **Who is it for?** — Consumer, enterprise, developer, creative professional
- **What feeling?** — Premium, playful, minimal, bold, calm, technical
- **What context?** — Desktop app, mobile web, marketing site, dashboard

## 1. THE THREE DIALS (Core Configuration)

Three sliders (1-10) that define the design personality:

| Dial | Low (1-3) | Mid (4-7) | High (8-10) |
|------|-----------|-----------|-------------|
| **VARIANCE** | Centered, predictable | Balanced, modern | Bold, asymmetric |
| **MOTION** | Subtle micro-interactions | Standard transitions | Complex choreography |
| **DENSITY** | Spacious, breathing | Standard rhythm | Dense, information-rich |

For a music player app: VARIANCE 5-7, MOTION 4-6, DENSITY 5-7.

## 2. DESIGN ENGINEERING DIRECTIVES (Bias Correction)

- **No generic gradients** — Every gradient must have a reason
- **No centered hero unless justified** — Asymmetric layouts are often better
- **No stock photos** — Use meaningful visuals or abstract shapes
- **No blue-for-everything** — Find the palette that fits the product
- **No rounded-everything** — Mix border radius intentionally
- **No shadow-stacking** — Use elevation purposefully
- **No animation-for-the-sake-of-it** — Every motion serves a purpose
- **No placeholder text** — Use real or realistic content

## 3. CONTEXT-AWARE PROACTIVITY

- If the brief mentions "music player" → think playback controls, album art, waveform visualizations
- If "desktop app" → think system integration, keyboard shortcuts, dense but organized
- If "dark mode" → don't just invert colors, redesign for dark surfaces
- If "minimal" → not empty, but intentionally sparse

## 4. PRE-FLIGHT CHECK

Before shipping any design:
- [ ] Does this look like it was crafted, not assembled?
- [ ] Is there a clear visual hierarchy?
- [ ] Would this stand out in a Dribbble shot?
- [ ] Are the interactions considered?
- [ ] Is the typography intentional?
- [ ] Does the color palette tell a story?

## 5. APPLICATION

When applying to an existing project:
1. Read the existing design language
2. Identify what feels generic or templated
3. Apply improvements that maintain consistency
4. Don't redesign everything — polish what exists
5. Focus on the highest-impact areas first

---

## Premium music-app references — Vinylpod & MD Vinyl

**Provenance** — App Store listings parsed and their screenshots downloaded and *visually reviewed* (2026-10-01):

- VinylPod – Music Widget: https://apps.apple.com/us/app/vinylpod-music-widget/id6443989711
- MD Vinyl Music App: https://apps.apple.com/us/app/md-vinyl-music-app/id1606306441

Observed: all 5 iPhone screenshots of each app plus 2 MD Vinyl iPad screenshots, each taken from its own page's `product_media_phone_` / `product_media_pad_` shelf. **Not observed:** any live, interactive in-app album/detail screen — both listings ship only poster-style marketing frames. In-app chrome below is described from those frames; anything marked *(inferred)* is inference, not a captured screen.

### What each app actually looks like

**Vinylpod** (coral→red poster series: "Vinyl on your phone", "Widgets control music", "Floating on the screen", "Supports Apple Music & Spotify", "Landscape dark mode")

- Hero is a literal turntable: black grooved disc with album art circle-cropped into the center label, silver tonearm with suction pivot, standing on a near-white surface. In the connect screen the sleeve is a rounded square with the disc peeking out behind its right edge.
- "Landscape dark mode" shows the same player on three grounds: amber-gradient wallpaper, white, and flat near-black. Dark mode has no glow and no navy — just a darker neutral.
- Now-playing type: left-aligned bold title, one gray subtitle step below, nothing else competing. Transport = circles (one thin spindle ring + two filled buttons) or plain glyphs.
- Chrome is monochrome across all five screens; the only saturated UI color anywhere is the green "Connect" text. Cards are white, large radius (~24px, approximate), borderless, softly shadowed.
- Signature: artwork supplies essentially all of the color; the UI never competes with it.

**MD Vinyl** (light poster series: "Your Music on Vinyl", "Phone as Turntable", "Control Music with Widgets", "Explore Your Favorite Artists", "Share Songs in Style"; plus iPad now-playing + library frames)

- Editorial-zine language: two-weight display headlines (extra-bold line + medium line), torn-paper B&W cutouts, rotated sticker labels ("PLAY"), marker scribbles, condensed heavy type ("TOP SONGS"), fine grain on pastel cards.
- Vinyl-as-object recurs everywhere: a full-bleed translucent splatter disc bleeding off the frame, tonearm, disc peeking behind sleeves, artwork as the disc's center label.
- The tracklist frame shows numbered rows — `01 Blue Motel 3'57"`, `02 I Like It 04:13`, `03 After 2AM` — index left, title, right-aligned duration.
- iPad now-playing: sleeve on the left, translucent disc + tonearm on the right, artist/title set vertically on the disc label, over a soft blue→orange wash that echoes the sleeve — an artwork-derived background.
- iPad library: dark wine ground whose color echoes the artwork *(inferred from the frame)*, 3D coverflow of covers, controls demoted to small floating pills (segmented "Albums | Playlists" top, icon toolbar bottom).
- Laurel badges ("6M+ Happy Users", "App Store Featured") are storefront furniture, not product UI.

### The shared "premium" signal — what to copy

1. **Artwork is the palette.** Chrome stays neutral; the screen takes its color from the current album.
2. **One hero object per screen** with generous margin around it; everything else small, quiet, edge-aligned.
3. **Two-step hierarchy, never three:** one dominant line, one clear gray step down — no three competing sizes in one view.
4. **Vinyl-as-object depth:** sleeve + disc + tonearm layering, slight tilt, soft lift shadows *on hero media only*.
5. **One accent, used once.** Fills are neutral; a single saturated color marks the primary action and nothing else.
6. **Soft geometry:** generous radii on hero media and cards, hairlines at most, no hard borders.
7. **Physical texture (grain, paper, sticker) as sparse seasoning**, not as a surface system.

Dial read for music-player work (this skill's presets): VARIANCE 5-7 (two-pane asymmetry, editorial moments), MOTION 4-6 (physical, short, user-gated), DENSITY 5-7 (dense lists, generous hero).

### Do not copy into Resonance (DESIGN.md collisions)

- MD Vinyl's pastel/multi-hue gradients and grain → DESIGN.md §7: single warm charcoal palette, "no AI neon/purple gradients". Bringing grain or pastel in would require an explicit numbered DESIGN.md decision.
- Frosted/glass cards and pill toolbars → §7 bans fake glassmorphism; the `--glass-*` tokens were deliberately deleted. Use the surface ladder + `--shadow-*` scale instead.
- Sans-black poster headlines → Resonance's display voice is Instrument Serif (`.heading-1 .heading-serif`); sans display is DM Sans 600 (`.display`). Describe typographic *intent* with the existing families; **never `@import` a webfont** — self-hosted WOFF2 remains a deferred product decision.
- Perpetual spin / looping decoration → decision 12 gates loops to user action, and the global `prefers-reduced-motion` rule in `src/app.css` zeroes durations anyway.
- Storefront trust badges → no place in a self-hosted client.

### Album page — direction (Resonance `src/routes/album/[id]/+page.svelte`)

Anchored on DESIGN.md **decision 14** (two-pane: sticky key-value rail + artefact/tracks). The references endorse this shape; they argue for *presence around the hero*, not a layout change.

1. **Hero artwork = sleeve on a shelf.** Keep `Artwork` at `w-44 / sm:w-56`, `--artwork-radius-hero` (16px), the existing lift shadow, `animate-scale-in`. Do not shrink it, wrap it in a bordered card, or add a halo. *(Deferred, needs sign-off)* a CSS-only "disc edge" peeking behind the sleeve — decorative circle built from existing surface + `--shadow-*` tokens, `aria-hidden`, no new fetch, no new color, static under reduced motion.
2. **Ambient wash is our artwork-derived backdrop** (MD Vinyl's most transferable move). The existing `blur-[60px] opacity-30` cover backdrop fading to `--bg` stays exactly as-is: same `coverUrl` from `getCoverArtUrl`, so no new request and no SSRF widening. Never raise opacity past ~0.35 — the warm canvas must dominate.
3. **Metadata rail = quiet chrome** (their demoted floating pills, in our idiom): sticky `13.5rem` aside, `.eyebrow` labels + `.meta` tabular values, `--border-subtle` row rules. No icons, fills, or accent color in the rail.
4. **Type: two steps.** `.eyebrow` "Album" micro-label → `.heading-1 .heading-serif` title (the serif *is* our heavy display — do not swap in a sans-black headline) → artist one gray step down (`--text-secondary`, `text-base font-medium`). Year, genre, track count and runtime live only in the rail as `.meta`.
5. **Track list stays DENSITY 5-7.** Keep the `--color-surface-2` panel with `--radius-xl`, `track-row-grid` (2rem / 1fr / 3.75rem / 4.75rem), `py-2.5` rows, mono tabular `#` and duration — this already *is* MD Vinyl's `01 Title … 3'57"` row, systematized. Keep every affordance: index → ▶ on hover, amber 3-bar VU + amber title for the current track, teal `CloudCheck` for downloaded, hover-gated queue/playlist buttons, `--track-row-bg-hover` step.
6. **Actions: one amber, one neutral, two ghosts.** Play = the single `.btn-primary` amber pill with `#141210` ink (decisions 7 + 13); Shuffle = neutral filled pill (`rgba(255,255,255,0.08)` surface step); Download + Star = ghost icons. Vinylpod spends its one saturated action color exactly once — match that economy; never add a second filled accent.
7. **Spacing rhythm:** keep the generous hero band (`px-8 pt-6 pb-8`), `gap-6 / md:gap-8` panes, artwork↔info `gap-6 / md:gap-8`, and the tight title group (`mb-2` title→artist, `mt-6`→actions). New elements join an existing group instead of starting a new one.
8. **Motion:** keep `animate-scale-in` / `animate-fade-in` and the `scale(0.98)` press. Any addition must be transform/opacity only, ≤260ms (`--transition-base` / `--transition-slow`), and inherits the global reduced-motion zeroing in `src/app.css`. No loop on this page (decision 12).

**Token changes required: none.** A future pass that wants a new value (hero ambient opacity, a hero-specific shadow) must raise it as an explicit numbered DESIGN.md decision — never invent colors inline.

**Deferred (not proposed now):** MD Vinyl-style coverflow browse, share-card/poster export, grain or texture surfaces, self-hosted WOFF2 vendoring — each needs its own decision before implementation.
