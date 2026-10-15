# Reference set (set B — the current canon)

Five references, chosen because they are **music players built against the same protocol we
speak** (Subsonic / OpenSubsonic / Navidrome) rather than general UI galleries. The previous
set — ten web component galleries — is archived under `extracted/web-galleries/` and described
at the bottom of this file.

Ordered by what each one is for: the feature-maximal client, the speed client, the two halves of
MD Vinyl (its stage, and its Android widgets/motion), and the polish reference.

## The set

| #   | Reference              | Source kind                          | Platform                                           | Mode                                          | Why it is in the set                                                                                                                                                                                                                                                                                           |
| --- | ---------------------- | ------------------------------------ | -------------------------------------------------- | --------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | **NaviBeat**           | public pages + Linux repo            | Apple ×5 + CarPlay, Linux, Windows, Android (beta) | dark, 6 accent presets + picker               | The feature-maximal client. Anything a Navidrome user can be sold, it has — so it is the inventory to beat and the source of the accent-colour, diagnostics-consent and "document the limit" patterns                                                                                                          |
| 2   | **AmpSonic**           | public pages + Navidrome guide       | Mac, iPhone, CarPlay                               | dark-first                                    | The **speed** client: local index, as-you-type search, pin/hide Home rows, configurable player buttons, and the clearest written audio-path spec of the four (gapless, equal-power crossfade with album-exception, ReplayGain option set, 10-band EQ)                                                          |
| 3   | **MD Vinyl — stage**   | App Store listing + public inventory | iOS, Android                                       | themed stages: near-black / cream / saturated | The now-playing screen as a **physical object**: art as a spinning platter on a desk with a tonearm. The single biggest visual gap between Resonance and the reference feel                                                                                                                                    |
| 4   | **MD Vinyl — Android** | shipped APK v2.6.7 (read-only)       | Android                                            | 5 widget themes                               | The **only reference we could count rather than guess**: widget size matrices, layout/drawable/animator/interpolator counts, minSdk/targetSdk, and the exact permission set a real background music app declares. Also the negative reference — what we refuse to ship (attribution, crash telemetry, billing) |
| 5   | **Apple Music Web**    | logged-out player shell              | web (Svelte shell)                                 | light + dark                                  | **Polish and restraint**: neutral chrome, artwork as the only colour, edge-peek shelves, hairlines instead of boxes, and a translucent blurred pill used as _deliberate, isolated_ layering. Same framework family as ours                                                                                     |

Sources per reference are listed in each `extracted/<reference>.md`, and the full feature-level
recon (in our own words) is in `replica/navibeat.md`, `replica/ampsonic.md`,
`replica/mdvinyl-android.md` and `replica/recon.md`.

## What the set can and cannot answer

It answers the questions set A could not:

- **What should the now-playing screen be?** (3, 5) — a stage with a physical object on it,
  not a card with artwork.
- **Should the chrome carry blur?** (3, 4, 5) — yes, on **overlay** surfaces; MD Vinyl does it
  in-ship and Apple's own chrome recipe is a translucent tint with a blur behind it.
- **How should the vinyl move?** (4) — as a state machine with speed variants and an eccentric
  wobble, with the easing in named resources rather than inline values.
- **What does an Android widget need?** (4) — a **size matrix × a small theme set**, not one
  widget and not five bespoke palettes.
- **What must the audio settings look like to be credible?** (1, 2) — gapless, equal-power
  crossfade with an album exception, ReplayGain with track/album modes and clip prevention,
  a 10-band EQ with a curve and named presets, and a badge that states what is actually playing.
- **How should a limit be communicated?** (1, 2) — in writing, in the product, before the user
  hits it.

It cannot answer these, and we do not pretend otherwise:

- **Accessibility measured against real usage.** Only notes and claims are public (contrast and
  dark-interface posture). Resonance's audited ratios, focus ring, skip link and reduced-motion
  rules are ours, and they are enforced by tests — no reference in the set documents measurable
  accessibility the way this repo does. See `docs/evidence-matrix.md`.
- **Linux/desktop conventions** (window chrome, MPRIS, system tray). All five references are
  mobile-or-macOS; the desktop shell follows the platform, not the set.
- **Exact colour and motion values.** Not censused, so anything numeric is either measured in
  this repo (glass envelope, contrast ratios) or labelled as approximate.

## Limitations

1. **Nothing here is a design source to copy.** Clean-room: patterns, proportions, structure and
   counts only. No asset, drawable, layout, string, palette file, logo, editorial copy or line of
   code from any reference is extracted, committed or shipped. Captures stay gitignored in
   `replica/screens/`.
2. **Observational, not census.** Set B's numbers are approximate except the APK inventory's
   counts. Values marked approximate are validated by a probe or test before they change shipped UI.
3. **Version skew.** Android MD Vinyl 2.6.7 vs iOS 3.8.2 — patterns present in both are treated as
   stable, and a pattern seen in only one is treated as Medium confidence at best.
4. **Feature inventory is not endorsement.** `docs/competitive/README.md` scores the whole
   102-app directory; the ADR-0007 cut list (Rockbox sync, `--tui`, Library Doctor write-back,
   CarPlay/Duo equivalents, 12 languages) records what we deliberately do **not** build.

## Archived pack (set A — 2026-09 web-gallery crawl)

Ten component/design galleries were crawled and censused to ground the first UI pass:
amicro, threeui, curated.design, recent.design, 21st.dev, skiper-ui, transitions.dev, aicss.dev,
godly.design, undraw.co — **559 item audits, 557 screenshots, 1,239 gallery tiles, 10 a11y
probes**. They are kept because they are the measured evidence behind `decisions.md` rows 1–15
(palette, hairline cards, softened shadows, serif display type, mono metadata, the 14px body
floor, the floating pill, the motion gate, the a11y bar, the two-pane album detail), all of which
still ship.

The old site table, capture summary and its limitations are preserved verbatim inside
`extracted/web-galleries/` with the extractions. The reason the set changed is in
`decisions.md`: it was a sample of web component galleries, and the brief is to build a music
player.
