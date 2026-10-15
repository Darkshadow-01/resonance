# Recon map: MD Vinyl (iOS/Android) + Apple Music Web (design-language slice)

Scope: **design language only** — frontend/UI-UX patterns, widget concepts (MD
Vinyl), and polish/cleanliness (Apple Music Web). Functionality is _not_ being
cloned; Resonance already has the features (library, player, queue, search,
playlists, downloads, scrobbling).
For: Resonance users (per user request: "analyse mdvinyl for the frontend,
ui/ux and widgets and apple music web for the polishness and clean").
Date: 2026-10-15

Clean-room: patterns observed from public sources, described in our own words.
No assets, copy, code, or identifiers from either app may ship. Reference
screenshots in `replica/screens/` are gitignored and never shipped.

## Sources

| #   | source                                        | URL / location                                                            | notes                                                            |
| --- | --------------------------------------------- | ------------------------------------------------------------------------- | ---------------------------------------------------------------- |
| 1   | 60fps.design MD Vinyl UI/UX analysis          | https://60fps.design/apps/md-vinyl                                        | public interaction inventory (full shots gated — previews only)  |
| 2   | App Store listing (MD Vinyl)                  | https://apps.apple.com/us/app/md-vinyl-music-app/id1606306441             | widget screenshots, accessibility claims, release notes (v3.8.2) |
| 3   | Google Play listing (MD Vinyl)                | https://play.google.com/store/apps/details?id=tech.miidii.mdvinyl_android | in-app theme screenshots (Main Theme dark/cream), widget cards   |
| 4   | Apple Music web player (logged-out `/us/new`) | https://music.apple.com/us/new                                            | light + dark captures; the app shell is Svelte (same as ours)    |

## Core feel (one sentence each)

- **MD Vinyl**: playback is a _physical object_ — album art is a spinning
  vinyl platter on a themed stage with a tonearm; the widget extends that
  object to the OS home screen.
- **Apple Music Web**: the chrome is _invisible neutral_ — near-black/white
  surfaces, one accent (red) reserved for CTAs, and the artwork is the only
  color on screen; polish comes from spacing rhythm and typographic
  restraint, not decoration.

## Reference screens observed

| ID    | screen                        | state captured        | what we studied                                             |
| ----- | ----------------------------- | --------------------- | ----------------------------------------------------------- |
| AM-S1 | Apple Music `/us/new` fold    | light + dark          | sidebar, eyebrow labels, hero cards                         |
| AM-S2 | `/us/new` scrolled (2 depths) | light + dark          | shelves, song-row grid, mini-player                         |
| MV-S1 | App Store product page        | desktop               | widget screenshots, Now Spinning card, accessibility list   |
| MV-S2 | Google Play listing           | desktop               | in-app themes (turntable stage), widget cards               |
| MV-S3 | 60fps.design app page         | interaction inventory | motion vocabulary (needle drop, 3D picker, widget carousel) |

## Resonance surfaces these patterns land on

| ID   | surface                                   | where                                                                     |
| ---- | ----------------------------------------- | ------------------------------------------------------------------------- |
| R-S1 | App shell (sidebar / bottom nav)          | `Sidebar.svelte`, `BottomNav.svelte`                                      |
| R-S2 | Home                                      | `routes/+page.svelte` (sections, `AlbumCard`, recently-played `TrackRow`) |
| R-S3 | Full player (vinyl mode)                  | `Player/FullPlayer.svelte`, pref `full`/`simplified`/`off`                |
| R-S4 | Collapsed player (<768px)                 | `Player/NowPlaying.svelte`                                                |
| R-S5 | Landing (logged-out)                      | `views/Landing.svelte`                                                    |
| R-S6 | List pages (album/artist/search/playlist) | `VirtualList`, `TrackRow`, `ArtistRow`                                    |
| R-S7 | Command palette                           | `CommandPalette/`                                                         |

## Patterns worth adopting

### From Apple Music Web (polish & clean) — slice 12

1. **Neutral canvas, artwork-as-color**: chrome uses only neutral surfaces
   (dark: near-black sidebar ≈ `#0a0a0a`, content ≈ `#1e1e1e`, elevated
   ≈ `#2a2a2a`; light: white/`#f5f5f5`); the single accent (red `#fc3c44`)
   appears only on CTAs/brand. No colored nav, no gradients in chrome.
2. **Quiet active states**: sidebar active item = subtle lighter _pill_,
   never a saturated highlight; icon+label same color as inactive, surface
   does the signaling. Hover adds a fainter pill.
3. **Eyebrow + header + chevron rhythm**: 11px uppercase letterspaced gray
   eyebrow ("UPDATED PLAYLIST"), ~28px semibold section title with `›`
   affordance, uniform grid below. Page titles ~40px.
4. **Uniform artwork rules**: ~16px radius, no shadow, no overlay borders;
   captions _below_ art with tight 4–6px title/subtitle gap; only hero cards
   overlay text (bottom gradient scrim).
5. **Dense rows with hairlines**: 48px art, two-line title/artist stack,
   trailing actions; separators are near-invisible hairlines, not boxes.
6. **Edge-peek shelves**: horizontal rows intentionally clip the next card
   at the viewport edge as the scroll affordance (no scrollbar chrome).
7. **Intentional layering (the overlap done right)**: the floating mini
   player is a translucent blurred _pill_ that deliberately sits above
   content with backdrop-blur — layering reads as design because it is
   isolated, translucent, and centered. (Directly relevant: our overlap
   complaint is _accidental_ text-on-text collisions — the fix is defining
   which layers exist and giving transient surfaces blur/containment.)
8. **Elevation by surface, not borders**: dark theme separates regions by
   background steps, not strokes.

### From MD Vinyl (frontend / UI-UX / widgets) — slice 12 (small) + later

9. **The now-playing screen is a stage**: album art as platter + tonearm on a
   colored/dark "desk" surface; controls styled as hardware (knobs,
   transport row). Resonance already has vinyl mode (`full`/`simplified`) —
   the borrow is the _stage treatment_ (surface + depth), not a 3D rebuild.
10. **Motion identity = one physical metaphor**: needle-drop on play,
    continuous slow spin while playing (tied to playback state), calm
    everything-else. 60fps.design inventory: play/pause needle interaction,
    3D album picker, perspective list transitions, widget carousel.
11. **Widgets as first-class playback surfaces**: Now Spinning card (art +
    transport), round vinyl widget, extra-large art cards. For Resonance:
    in-app now-playing mini-card with spinning art when vinyl mode is on
    (feasible now); true Android home-screen widgets need native Kotlin
    work (recorded as `could`).
12. **Accessibility posture worth matching** (their claims): dark interface,
    don't rely on color alone, sufficient contrast — ours must pass the
    same bar.

## Design tokens observed (approximate — eyeballed from captures, verify

against `replica/screens/` during implementation)

```
Apple Music dark:  chrome #0a0a0a · content #1e1e1e · elevated #2a2a2a
                   text primary #f5f5f5 · secondary ≈ 60% white · accent #fc3c44
Apple Music light: chrome #ffffff · content #f5f5f5 · text #1d1d1f
Type:              one family; page 40/700 · section 28/600 · body 14–16/400–500
                   eyebrow 11 uppercase +0.06em gray
Radius:            artwork ~16 · pills full-round · hero ~16
Spacing:           section gap ~56–64 · grid gap ~16–24 · row ~56–64 h / 48 art
Glass:             player pill: translucent + backdrop-blur 20–40, centered
MD Vinyl:          widget radius ~20–24 · platter = art circle + center label
                   stage bgs: near-black, cream, saturated color (themed)
Motion:            vinyl spin continuous w/ playback · needle drop on play
                   (spring) · list transitions use perspective · reduced-motion
                   honored
```

## Feature matrix

See `features.csv`. Must: 7, should: 5, could: 4, skip: 3.

## Out of scope (cannot or should not be cloned)

- Any asset, playlist copy, editorial text, logo, or screen design _pixel
  copy_ from either app (clean-room).
- MD Vinyl's paywall/subscription/ads UX.
- Apple Music's content catalog, editorial curation, and subscription UI.
- True 3D/skeuomorphic rebuilds of MD Vinyl's picker — Resonance keeps its
  own simplified vinyl mode and grows the metaphor through surface +
  motion, not WebGL.

## Size

Reference screens 5, Resonance surfaces targeted 7. Hard parts: overlap
audit (R-S1/R-S2/R-S6 layout bugs), keeping the design ratchet (T27) green,
motion on Svelte 5 (`motion-svelte`). Size: **M**.
